// Short original interface sounds, separate from TTS and the desktop mixer.
use std::{io::Write,process::{Command,Stdio},sync::{OnceLock,mpsc::{sync_channel,SyncSender}},thread,time::Duration};
#[derive(Clone,Copy)]
pub enum Cue { Open, Close, Drop, Done, Error, Tap }
fn samples(cue:Cue,volume:u8)->Vec<u8>{
    let (length,start,end):(usize,f64,f64)=match cue{
        Cue::Open=>(3500,410.,890.),Cue::Close=>(2950,670.,290.),
        Cue::Drop=>(5050,510.,1200.),Cue::Done=>(5700,780.,1100.),
        Cue::Error=>(6100,380.,175.),Cue::Tap=>(1650,880.,550.)
    };
    let mut pcm=Vec::with_capacity(length*2);
    let mut phase=0.0_f64;
    let gain=(volume.min(100) as f64/100.).powf(1.35)*12300.;
    for i in 0..length{
        let t=i as f64/(length-1) as f64;
        let freq=start+(end-start)*(1.-(1.-t).powi(3));
        phase+=std::f64::consts::TAU*freq/24000.;
        let envelope=(t*25.).min(1.)*(1.-t).powi(3);
        let y=phase.sin()+0.18*(2.08*phase).sin()+0.06*(3.51*phase).sin();
        pcm.extend_from_slice(&((gain*y*envelope) as i16).to_le_bytes());
    }
    pcm
}
fn play(cue:Cue,volume:u8){
    let pcm=samples(cue,volume);
    for (app,fmt) in [("paplay","--format=s16le"),("pw-play","--format=s16")]{
        let Ok(mut child)=Command::new(app).args(["--raw","--channels=1","--rate=24000",fmt]).args((app=="pw-play").then_some("-"))
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {continue};
        if let Some(mut input)=child.stdin.take(){let _=input.write_all(&pcm);}
        for _ in 0..80 {
            if let Ok(Some(status))=child.try_wait(){
                if status.success(){return}
                break
            }
            thread::sleep(Duration::from_millis(12));
        }
        let _=child.kill();let _=child.wait();
    }
}
pub fn emit(cue:Cue,volume:u8){
    if volume==0{return}
    static TX:OnceLock<SyncSender<(Cue,u8)>>=OnceLock::new();
    let tx=TX.get_or_init(||{
        let (tx,rx)=sync_channel(2);
        thread::spawn(move||while let Ok((c,v))=rx.recv(){play(c,v);});
        tx
    });
    let _=tx.try_send((cue,volume));
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn silence_and_envelope(){
        for c in [Cue::Open,Cue::Close,Cue::Drop,Cue::Done,Cue::Error,Cue::Tap]{
            assert!(samples(c,0).iter().all(|v|*v==0));
            let x=samples(c,100);
            assert!(x.iter().any(|v|*v!=0));
            assert_eq!(&x[..2],&[0,0]);assert_eq!(&x[x.len()-2..],&[0,0]);
        }
    }
}
