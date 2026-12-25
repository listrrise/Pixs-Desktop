//! Optional local wallpaper accent; no screen capture or network.
use std::{process::Command,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},thread,time::Duration};
pub fn worker()->(Arc<AtomicBool>,mpsc::Receiver<Option<[u8;3]>>){
    let enable=Arc::new(AtomicBool::new(false));
    let flag=enable.clone();let(tx,rx)=mpsc::sync_channel(1);
    let script=std::env::current_exe().ok().and_then(|p|p.parent()?.parent()?.parent().map(|d|d.join("wallpaper.py")));
    thread::spawn(move||{
        while !flag.load(Ordering::Relaxed){thread::sleep(Duration::from_millis(300));}
        loop{
            if flag.load(Ordering::Relaxed){
                let rgb=script.as_ref().and_then(|p|{
                    let out=Command::new("python3").arg(p).output().ok()?;
                    if !out.status.success(){return None}
                    let vals=std::str::from_utf8(&out.stdout).ok()?.split_whitespace().map(str::parse::<u8>).collect::<Result<Vec<_>,_>>().ok()?;
                    if vals.len()!=3{return None}
                    Some([vals[0],vals[1],vals[2]])
                });
                if let Err(mpsc::TrySendError::Disconnected(_))=tx.try_send(rgb){return}
            }
            // Poll only while a wallpaper mode is selected.
            for _ in 0..15{thread::sleep(Duration::from_millis(300));if !flag.load(Ordering::Relaxed){break}}
            while !flag.load(Ordering::Relaxed){thread::sleep(Duration::from_millis(300));}
        }
    });
    (enable,rx)
}
