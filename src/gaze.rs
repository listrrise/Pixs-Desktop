//! Optional, read-only local cursor position. No screenshots, logging or remote
//! transport. A bounded worker is inactive whenever the preference is off.
use std::{io::{Read,Write},os::unix::net::UnixStream,path::PathBuf,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{self,Receiver}},thread,time::Duration};
pub type Point=(f64,f64);
pub fn parse(s:&str)->Option<Point>{
    // Hyprland cursorpos JSON is a flat object with numeric x and y.
    let s=s.trim().strip_prefix('{')?.strip_suffix('}')?;
    let(mut x,mut y)=(None,None);
    for field in s.split(','){
        let(key,value)=field.split_once(':')?;
        let n=value.trim().parse::<f64>().ok()?;
        if !n.is_finite(){return None}
        match key.trim().trim_matches('"'){"x"=>x=Some(n),"y"=>y=Some(n),_=>{}}
    }
    let(x,y)=(x?,y?);if x.abs()>100_000.||y.abs()>100_000.{None}else{Some((x,y))}
}
fn sample(path:&PathBuf)->Option<Point>{
    let mut socket=UnixStream::connect(path).ok()?;
    // Hyprland IPC is synchronous: open, write immediately, then close.
    let timeout=Some(Duration::from_millis(120));
    socket.set_read_timeout(timeout).ok()?;socket.set_write_timeout(timeout).ok()?;
    socket.write_all(b"j/cursorpos").ok()?;
    let mut buf=Vec::with_capacity(128);let mut chunk=[0u8;256];
    while buf.len()<1024{
        let n=socket.read(&mut chunk).ok()?;if n==0{break}
        buf.extend_from_slice(&chunk[..n]);if buf.contains(&b'}'){break}
    }
    drop(socket);
    parse(std::str::from_utf8(&buf).ok()?)
}
pub fn worker()->(Arc<AtomicBool>,Receiver<Point>){
    let enable=Arc::new(AtomicBool::new(false));let flag=Arc::clone(&enable);
    let(tx,rx)=mpsc::sync_channel(1);
    let path=std::env::var_os("XDG_RUNTIME_DIR").zip(std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE"))
        .map(|(r,s)|PathBuf::from(r).join("hypr").join(s).join(".socket.sock"));
    thread::spawn(move||loop{
        if flag.load(Ordering::Relaxed){
            if let Some(ref path)=path{if let Some(p)=sample(path){
                match tx.try_send(p){Err(mpsc::TrySendError::Disconnected(_))=>return,_=>{}}
            }}
        }
        // Five lightweight reads per second at most; no IPC while disabled.
        thread::sleep(Duration::from_millis(200));
    });
    (enable,rx)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn position(){assert_eq!(parse("{\"x\": 1910, \"y\": 27}"),Some((1910.,27.)));assert_eq!(parse("{ \"y\": -12.5, \"x\": 10 }"),Some((10.,-12.5)));assert!(parse("{\"x\":NaN,\"y\":2}").is_none());assert!(parse("123, 456").is_none());}
}
