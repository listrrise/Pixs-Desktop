//! Private UI-owned dictation process, independent of the remote protocol.
use std::{io::{BufRead,BufReader,Write},process::{Child,Command,Stdio},sync::mpsc::{self,Receiver},thread};
pub struct Voice {
    child:Option<Child>, rx:Option<Receiver<String>>, pub page:bool,
    pub status:String, pub draft:String, pub answer:Option<String>, pub listening:bool, pub failed:bool, stopping:bool,
}
impl Voice {
    pub fn new()->Self{Self{child:None,rx:None,page:false,status:"Выключено".into(),draft:String::new(),answer:None,listening:false,failed:false,stopping:false}}
    pub fn active(&self)->bool{self.child.is_some()}
    pub fn indicator(&self)->[f64;4]{if self.listening{[1.,0.24,0.34,1.]}else{[1.,0.68,0.18,1.]}}
    pub fn start(&mut self){
        if self.child.is_some(){return}
        self.failed=false;self.listening=false;self.stopping=false;
        let script=match std::env::var_os("PIXS_VOICE_HELPER"){Some(s)=>s,None=>{self.error("Голос доступен после обычного запуска Pixs");return}};
        match Command::new("python3").arg(script).arg("listen").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn(){
            Ok(mut child)=>{
                let stdout=child.stdout.take().unwrap();
                let(tx,rx)=mpsc::channel();
                thread::spawn(move||{for line in BufReader::new(stdout).lines(){match line{Ok(s)=>if tx.send(s).is_err(){break},Err(_)=>break}}});
                self.child=Some(child);self.rx=Some(rx);self.status="Подключаю микрофон…".into();
            }
            Err(_)=>self.error("Не удалось запустить голосовой ввод"),
        }
    }
    fn error(&mut self,msg:&str){self.failed=true;self.listening=false;self.status=msg.into();}
    pub fn stop(&mut self){
        if let Some(child)=self.child.as_mut(){self.stopping=true;if let Some(mut stdin)=child.stdin.take(){let _=stdin.write_all(b"X");}}
        self.rx=None;self.listening=false;self.status="Выключено".into();self.failed=false;
    }
    pub fn tick(&mut self,enabled:bool)->bool{
        let mut changed=false;
        if enabled&&self.child.is_none()&&!self.failed{self.start();changed=true;}
        if !enabled&&self.rx.is_some(){self.stop();changed=true;}
        let messages:Vec<_>=self.rx.as_ref().map(|r|r.try_iter().collect()).unwrap_or_default();
        for msg in messages{
            changed=true;
            if msg=="LISTENING"{self.listening=true;self.status="Слушаю…".into();}
            else if let Some((kind,value))=msg.split_once(' '){
                if let Some(s)=super::decode_hex(value){
                    match kind{
                        "TEXT"=>{let combined=if self.draft.is_empty(){s}else{format!("{} {}",self.draft,s)};self.draft=combined.chars().rev().take(600).collect::<Vec<_>>().into_iter().rev().collect();self.status="Слушаю…".into();}
                        "ERROR"=>self.error(&s),
                        "ANSWER"=>self.answer=Some(s),
                        "NOTICE"|"SETUP"=>self.status=s,
                        _=>{}
                    }
                }
            }
        }
        if self.child.as_mut().map(|p|matches!(p.try_wait(),Ok(Some(_)))).unwrap_or(false){
            self.child=None;self.rx=None;self.listening=false;
            if enabled&&!self.failed&&!self.stopping{self.error("Микрофон отключился. Переключи голос.")}
            self.stopping=false;
            changed=true;
        }
        changed
    }
}
impl Drop for Voice{fn drop(&mut self){self.stop();if let Some(mut child)=self.child.take(){thread::spawn(move||{let _=child.wait();});}}}
