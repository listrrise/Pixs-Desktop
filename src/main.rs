//! Pixs native GTK3/Wayland layer-shell renderer, no Cargo dependencies.
//! The existing restricted desktop bridge supplies bounded line messages over stdin.
use std::{ffi::{c_char,c_int,c_uint,c_void,CString,CStr}, io::{self,BufRead,Write}, ptr,
          sync::mpsc::{self,Receiver}, thread, time::{Duration,Instant}};
use std::os::unix::{io::FromRawFd,net::UnixDatagram};
mod model;
mod island;
mod picker;
mod play;
mod studio;
mod motion;
mod pacing;
mod sfx;
use sfx::Cue;
use picker::{Page,Drawer};
mod settings;
mod gaze;
mod theme;
mod voice;
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
use settings::{Prefs,Hit,MENU_W,MENU_H,MARGIN_RIGHT,MARGIN_TOP};
use model::{Pose,Reaction};
type P = *mut c_void;
type B = c_int;
const S: i32 = 1024;
const W: i32 = 1920;
const H: i32 = 1080;
fn expected_size()->(i32,i32){
    let n=|k:&str,d:i32|std::env::var(k).ok().and_then(|v|v.parse::<i32>().ok()).filter(|v|*v>=480&&*v<=16384).unwrap_or(d);
    (n("PIXS_WIDTH",W),n("PIXS_HEIGHT",H))
}
const OPEN: f64 = 0.65;
const CLOSE: f64 = 0.54;

#[link(name="gtk-layer-shell")]
extern "C" {
    fn gtk_layer_is_supported()->B;
    fn gtk_layer_init_for_window(w:P);
    fn gtk_layer_set_namespace(w:P,s:*const c_char);
    fn gtk_layer_set_layer(w:P,layer:c_int);
    fn gtk_layer_set_anchor(w:P,edge:c_int,anchor:B);
    fn gtk_layer_set_margin(w:P,edge:c_int,margin:c_int);
    fn gtk_layer_set_exclusive_zone(w:P,zone:c_int);
    fn gtk_layer_set_keyboard_mode(w:P,mode:c_int);
}
#[link(name="gtk-3")]
#[link(name="gdk-3")]
extern "C" {
    fn gtk_init_check(argc:*mut c_int,argv:*mut *mut *mut c_char)->B;
    fn gtk_window_new(kind:c_int)->P;
    fn gtk_window_set_default_size(w:P,width:c_int,height:c_int);
    fn gtk_window_resize(w:P,width:c_int,height:c_int);
    fn gtk_window_set_resizable(w:P,b:B);
    fn gtk_window_set_title(w:P,t:*const c_char);
    fn gtk_window_set_decorated(w:P,decorated:B);
    fn gtk_window_set_accept_focus(w:P,b:B);
    fn gtk_window_set_focus_on_map(w:P,b:B);
    fn gtk_container_add(w:P,child:P);
    fn gtk_overlay_new()->P;
    fn gtk_overlay_add_overlay(overlay:P,child:P);
    fn gtk_entry_new()->P;
    fn gdk_atom_intern_static_string(s:*const c_char)->P;
    fn gtk_clipboard_get(atom:P)->P;
    fn gtk_clipboard_set_text(clipboard:P,text:*const c_char,len:c_int);
    fn gtk_entry_get_text(w:P)->*const c_char;
    fn gtk_entry_set_text(w:P,text:*const c_char);
    fn gtk_entry_set_placeholder_text(w:P,text:*const c_char);
    fn gtk_entry_set_max_length(w:P,len:c_int);
    fn gtk_entry_set_width_chars(w:P,len:c_int);
    fn gtk_widget_set_halign(w:P,align:c_int);
    fn gtk_widget_set_valign(w:P,align:c_int);
    fn gtk_widget_set_margin_start(w:P,margin:c_int);
    fn gtk_widget_set_margin_top(w:P,margin:c_int);
    fn gtk_widget_set_no_show_all(w:P,b:B);
    fn gtk_widget_show(w:P);
    fn gtk_window_set_focus(w:P,focus:P);
    fn gtk_widget_show_all(w:P);
    fn gtk_widget_hide(w:P);
    fn gtk_widget_get_visible(w:P)->B;
    fn gtk_widget_set_size_request(w:P,width:c_int,height:c_int);
    fn gtk_widget_add_events(w:P,events:c_int);
    fn gtk_widget_destroy(w:P);
    fn gtk_drawing_area_new()->P;
    fn gtk_event_box_new()->P;
    fn gtk_event_box_set_visible_window(w:P,b:B);
    fn gtk_event_box_set_above_child(w:P,b:B);
    fn gtk_widget_set_name(w:P,name:*const c_char);
    fn gtk_widget_set_app_paintable(w:P,b:B);
    fn gtk_widget_set_can_focus(w:P,b:B);
    fn gtk_widget_get_allocated_width(w:P)->c_int;
    fn gtk_widget_get_allocated_height(w:P)->c_int;
    fn gtk_widget_get_mapped(w:P)->B;
    fn gtk_widget_queue_draw(w:P);
    fn gtk_widget_add_tick_callback(w:P,cb:Option<extern "C" fn(P,P,P)->B>,data:P,
                                    notify:Option<extern "C" fn(P)>)->c_uint;
    fn gdk_frame_clock_get_frame_time(clock:P)->i64;
    fn gtk_widget_queue_draw_area(w:P,x:i32,y:i32,width:i32,height:i32);
    fn gtk_widget_get_window(w:P)->P;
    fn gtk_widget_set_visual(w:P,visual:P);
    fn gdk_screen_get_default()->P;
    fn gdk_display_get_default()->P;
    fn gdk_display_sync(d:P);
    fn gdk_event_get_coords(e:P,x:*mut f64,y:*mut f64)->B;
    fn gdk_event_get_button(e:P,b:*mut c_uint)->B;
    fn gdk_screen_get_rgba_visual(screen:P)->P;
    fn gtk_css_provider_new()->P;
    fn gtk_css_provider_load_from_data(p:P,data:*const c_char,len:isize,error:*mut P)->B;
    fn gtk_style_context_add_provider_for_screen(d:P,p:P,priority:c_uint);
    fn gdk_window_input_shape_combine_region(window:P,region:P,x:c_int,y:c_int);
    fn gdk_window_set_pass_through(window:P,enabled:B);
    fn gdk_window_get_pass_through(window:P)->B;
    fn gdk_window_set_opaque_region(window:P,region:P);
}
#[link(name="glib-2.0")]
extern "C" {
    fn g_main_loop_new(context:P,is_running:B)->P;
    fn g_main_loop_run(l:P);
    fn g_main_loop_quit(l:P);
    fn g_main_loop_unref(l:P);
    fn g_timeout_add(interval:c_uint,function:Option<extern "C" fn(P)->B>,data:P)->c_uint;
    fn g_unix_signal_add(signum:c_int,function:Option<extern "C" fn(P)->B>,data:P)->c_uint;
}
#[link(name="gobject-2.0")]
extern "C" {
    fn g_object_unref(o:P);
    fn g_signal_connect_data(instance:P,signal:*const c_char,handler:*const c_void,data:P,destroy:P,flags:c_uint)->usize;
}
#[link(name="cairo")]
extern "C" {
    fn cairo_region_create()->P;
 fn cairo_region_destroy(p:P);
    fn cairo_set_operator(c:P,op:c_int); fn cairo_paint(c:P);
    fn cairo_set_source_rgba(c:P,r:f64,g:f64,b:f64,a:f64);
    fn cairo_new_sub_path(c:P); fn cairo_new_path(c:P);
    fn cairo_arc(c:P,x:f64,y:f64,r:f64,a:f64,b:f64);
    fn cairo_move_to(c:P,x:f64,y:f64); fn cairo_line_to(c:P,x:f64,y:f64);
    fn cairo_curve_to(c:P,a:f64,b:f64,d:f64,e:f64,f:f64,g:f64);
    fn cairo_close_path(c:P); fn cairo_fill(c:P); fn cairo_fill_preserve(c:P);
    fn cairo_stroke_preserve(c:P); fn cairo_stroke(c:P); fn cairo_set_line_width(c:P,w:f64);
    fn cairo_save(c:P); fn cairo_restore(c:P); fn cairo_clip(c:P);
    fn cairo_rotate(c:P,angle:f64);
    fn cairo_translate(c:P,x:f64,y:f64); fn cairo_scale(c:P,x:f64,y:f64);
}
#[link(name="pango-1.0")]
extern "C" {
    fn pango_font_description_from_string(s:*const c_char)->P;
    fn pango_font_description_set_absolute_size(f:P,size:f64);
    fn pango_font_description_free(f:P);
    fn pango_layout_set_font_description(l:P,f:P);
    fn pango_layout_set_text(l:P,s:*const c_char,n:c_int);
    fn pango_layout_set_width(l:P,w:c_int);
    fn pango_layout_set_wrap(l:P,w:c_int);
    fn pango_layout_set_ellipsize(l:P,mode:c_int);
    fn pango_layout_set_height(l:P,h:c_int);
    fn pango_layout_set_spacing(l:P,spacing:c_int);
    fn pango_layout_get_pixel_size(l:P,w:*mut c_int,h:*mut c_int);
}
#[link(name="pangocairo-1.0")]
extern "C" {
    fn pango_cairo_create_layout(c:P)->P;
    fn pango_cairo_show_layout(c:P,l:P);
}

fn cs(s:&str)->CString { CString::new(s.replace('\0',"")).unwrap() }
#[cfg(test)]
fn ease(t:f64)->f64 {settings::smooth(t)}
fn decode_hex(s:&str)->Option<String>{
    if s.len()>2400 || s.len()%2!=0{return None}
    let bytes=s.as_bytes(); let digit=|b:u8|->Option<u8>{match b {b'0'..=b'9'=>Some(b-b'0'),b'a'..=b'f'=>Some(b-b'a'+10),b'A'..=b'F'=>Some(b-b'A'+10),_=>None}};
    let mut out=Vec::with_capacity(bytes.len()/2);
    for a in bytes.chunks_exact(2){out.push(digit(a[0])?*16+digit(a[1])?);}
    String::from_utf8(out).ok()
}
// A preview only evaluates model poses. No MOVE/REACT IPC events, screenshots
// or input commands are emitted by this state machine.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum TestKind{Action(Reaction),Success,Error,Drop,Spring}
impl TestKind{
    fn parse(name:&str)->Option<Self>{match name{
        "spring"=>Some(Self::Spring),"drop"=>Some(Self::Drop),"success"=>Some(Self::Success),"error"=>Some(Self::Error),
        other=>Reaction::parse(other).map(Self::Action),
    }}
    fn duration(self)->f64{match self{Self::Action(r)=>r.duration(),Self::Drop=>OPEN+CLOSE+1.5,Self::Spring=>play::LEN+0.66,Self::Success=>model::CELEBRATION_LEN,Self::Error=>0.8}}
    fn apply(self,p:&mut Pose,t:f64,variant:u8){match self{
        Self::Spring=>{},
        Self::Drop=>{p.pitch+=0.18*(std::f64::consts::PI*t/self.duration()).sin();}
        Self::Action(r)=>r.apply(p,t.min(r.duration())),
        Self::Success=>model::celebration(p,t,variant),
        Self::Error=>{let u=(t/0.8).clamp(0.,1.);p.roll+=0.24*(std::f64::consts::TAU*3.*u).sin()*(std::f64::consts::PI*u).sin().powi(2);p.blink=model::blink(u,0.5,0.25);}
    }}
}
#[derive(Clone,Copy)]
struct Preview{kind:TestKind,started:Option<Instant>,reopen:bool,variant:u8}
impl Preview{
    fn advance(&mut self,now:Instant,menu_progress:f64,speed:f64)->bool{
        if let Some(start)=self.started{
            return now.saturating_duration_since(start).as_secs_f64()*speed>=self.kind.duration()+0.18
        }
        // Begin only after the settings window has fully shrunk.
        if menu_progress<=0.001{self.started=Some(now);}
        false
    }
}
enum Event {Chat(String,String), Move(f64,f64), Activity(String,u64), Reply(String,u64), React(Reaction), ReactEnd, Done(String,u64,bool,bool), Test(TestKind), Clear, Quit}
fn event(line:&str)->Option<Event>{
    let mut p=line.split_whitespace();
    match p.next()?{
        "MOVE"=>{let x=p.next()?.parse::<i32>().ok()?;let y=p.next()?.parse::<i32>().ok()?;
            if !(0..W).contains(&x)||!(0..H).contains(&y)||p.next().is_some(){None}else{Some(Event::Move(x as f64,y as f64))}},
        "ACT"|"REPLY"|"DONE"|"FAIL"|"FINISH"=>{let op=line.split_whitespace().next()?;let n=p.next()?.parse::<u64>().ok()?;let s=decode_hex(p.next()?)?;
            if n==0||n>120||s.is_empty()||p.next().is_some(){return None}
            match op {"ACT"=>Some(Event::Activity(s,n)),"DONE"=>Some(Event::Done(s,n,true,true)),"FAIL"=>Some(Event::Done(s,n,false,true)),"FINISH"=>Some(Event::Done(s,n,true,false)),_=>Some(Event::Reply(s,n))}},
        "CHAT_REPLY"|"CHAT_ERROR"|"CHAT_EXEC"|"CHAT_PENDING"=>{let op=line.split_whitespace().next()?.to_string();let msg=decode_hex(p.next()?)?;if p.next().is_some()||msg.is_empty(){None}else{Some(Event::Chat(op,msg))}},
        "REACT"=>{let r=Reaction::parse(p.next()?)?;if p.next().is_some(){None}else{Some(Event::React(r))}},
        "END"=>if p.next().is_none(){Some(Event::ReactEnd)}else{None},
        "TEST"=>{let kind=TestKind::parse(p.next()?)?;if p.next().is_some(){None}else{Some(Event::Test(kind))}},
        "CLEAR"=>Some(Event::Clear),"QUIT"=>Some(Event::Quit),_=>None
    }
}
struct Chat {
    socket:UnixDatagram, model:String, vision:bool, capture:bool, page:bool, busy:bool,
    pending:Option<String>, entries:Vec<(String,String)>, selected:usize, entry:P,
}
impl Chat {
    fn send(&self,msg:&str)->bool{self.socket.send(msg.as_bytes()).is_ok()}
    fn remember(&mut self,question:String){self.entries.push((question,String::new()));if self.entries.len()>12{self.entries.remove(0);}self.selected=self.entries.len()-1;}
    fn answer(&mut self,msg:String){if let Some(last)=self.entries.last_mut(){last.1=msg;}self.selected=self.entries.len().saturating_sub(1);}
}
fn hex(s:&str)->String{s.as_bytes().iter().map(|b|format!("{:02x}",b)).collect::<Vec<_>>().join("")}
struct State {
    window:P, area:P, launcher:P, launcher_box:P, menu_window:P, menu_box:P, studio:studio::Studio, main:P, rx:Receiver<Event>,
    chat:Option<Chat>, voice:voice::Voice,
    mic_side:f64,mic_level:f64,prev_frame:Option<motion::Frame>,
    started:Instant, last:Instant, pacer:pacing::Pacer, input_check:Instant, ready:bool, quitting:bool, failed:bool,
    activity:String, act_until:Instant, width:f64, width_target:f64,
    reply:String, opened:Instant, close_at:Instant, closing:Option<Instant>,
    cursor:(f64,f64), velocity:f64, drawer:Option<Drawer>,controls:picker::Controls,play:play::Play,
    reaction:Option<(Reaction,Instant,Option<Instant>)>, celebration:Option<(u8,Instant,bool)>,
    variant:u8, seed:u64, next_blink:Instant, idle_blink:Option<Instant>,
    prefs:Prefs, edit_anchor:Option<(i32,i32)>, geometry:Option<(i32,i32,i32,i32,i32)>, theme_enable:Arc<AtomicBool>, theme_rx:Receiver<Option<[u8;3]>>, menu_open:bool, menu_progress:f64, ack:bool, save_failed:bool, preview:Option<Preview>,
    gaze_enable:Arc<AtomicBool>, gaze_rx:Receiver<gaze::Point>, gaze_target:(f64,f64), gaze_pose:(f64,f64), gaze_last:Instant, surfaces_changed:Instant,
}
impl State {
    fn speed(&self)->f64{self.prefs.speed()}
    fn positions(&self,w:i32,h:i32)->(i32,i32,i32,i32){
        let (x,y,mx,my)=settings::placement(self.prefs,w,h);
        let (mx,my)=self.edit_anchor.unwrap_or((mx,my));(x,y,mx,my)
    }
    fn idle(&self,now:Instant)->bool{self.preview.is_none() && now>=self.act_until && self.reaction.is_none() && self.celebration.is_none() && self.reply.is_empty()}
    fn begin_preview(&mut self,kind:TestKind,now:Instant)->bool{
        if !self.ready||!self.idle(now)||self.edit_anchor.is_some()||self.play.active()||self.studio.dragging(){return false}
        let reopen=self.menu_open||self.menu_progress>0.5;
        let variant=if kind==TestKind::Success{
            self.variant=model::random_next(&mut self.seed,self.variant);self.variant
        }else{self.variant};
        sfx::emit(match kind{TestKind::Drop=>Cue::Drop,TestKind::Error=>Cue::Error,TestKind::Success=>Cue::Done,_=>Cue::Tap},self.prefs.volume);
        self.preview=Some(Preview{kind,started:None,reopen,variant});
        self.menu_open=false;self.idle_blink=None;
        true
    }
    fn open_reply(&mut self,msg:String,n:u64,now:Instant){
        self.reply=msg;
        self.opened=now+Duration::from_secs_f64(if self.studio.open{0.}else{self.menu_progress*0.48/self.prefs.ui_speed()});
        self.close_at=self.opened+Duration::from_secs(n)+Duration::from_secs_f64(OPEN/self.prefs.ui_speed());self.closing=None;
        self.menu_open=false;self.edit_anchor=None;
    }
    fn save_prefs(&mut self){
        self.save_failed=if let Err(e)=self.prefs.save(){eprintln!("Pixs: settings not saved: {e}");true}else{false};
    }
    fn apply(&mut self, ev:Event, now:Instant){
        if self.play.held() || self.studio.dragging() {
            match &ev {
                Event::React(_)=>{println!("INPUT_BUSY");let _=io::stdout().flush();return}
                Event::Activity(_,_)|Event::Done(_,_,_,true)=>return,
                _=>{}
            }
        }
        if matches!(&ev, Event::Activity(_,_)|Event::React(_)|Event::Reply(_,_)|Event::Done(_,_,_,_)){
            self.play.cancel();
        }
        match ev {
            Event::Chat(kind,msg)=>{
                if let Some(ch)=self.chat.as_mut(){
                    ch.busy=false;ch.page=true;self.act_until=now;self.activity.clear();self.width_target=self.prefs.size() as f64;
                    if kind=="CHAT_PENDING"{self.studio.close();self.voice.page=false;ch.pending=Some(msg);self.reaction=None;self.menu_open=true;}
                    else{
                        ch.pending=None;ch.answer(msg.clone());
                        if kind!="CHAT_EXEC"{sfx::emit(Cue::Drop,self.prefs.volume);self.open_reply(msg,5,now);}
                    }
                }
            }
            Event::Move(x,y)=>{self.cursor=(x,y);}
            Event::Activity(msg,n)=>{self.edit_anchor=None;self.preview=None;self.activity=msg;self.act_until=now+Duration::from_secs(n);self.menu_open=false;}
            Event::Reply(msg,n)=>{sfx::emit(Cue::Drop,self.prefs.volume);self.preview=None;self.open_reply(msg,n,now);self.act_until=now;}
            Event::React(kind)=>{self.edit_anchor=None;self.preview=None;self.reaction=Some((kind,now,None));self.celebration=None;self.idle_blink=None;self.menu_open=false;self.ack=true;}
            Event::ReactEnd=>{if let Some((kind,start,_))=self.reaction{let d=kind.duration()/self.speed();let elapsed=now.saturating_duration_since(start).as_secs_f64();let finish=(elapsed/d).ceil().max(1.)*d;self.reaction=Some((kind,start,Some(start+Duration::from_secs_f64(finish))));}}
            Event::Done(msg,n,success,automatic)=>{
                self.edit_anchor=None;self.preview=None;
                if !automatic||self.prefs.auto_notify{sfx::emit(if success{Cue::Done}else{Cue::Error},self.prefs.volume);self.open_reply(msg,n,now);}
                self.menu_open=false;
                self.act_until=now;self.reaction=None;self.idle_blink=None;
                self.variant=model::random_next(&mut self.seed,self.variant);
                self.celebration=Some((self.variant,now,success));
            }
            Event::Test(kind)=>{
                let accepted=self.begin_preview(kind,now);
                println!("{}",if accepted{"TEST_OK"}else{"TEST_BUSY"});let _=io::stdout().flush();
            }
            Event::Clear=>{if !self.reply.is_empty(){self.closing=Some(now)}}
            Event::Quit=>{self.quitting=true}
        }
    }
    fn pose(&self,now:Instant)->Pose{
        let mut p=Pose::neutral();
        if let Some((kind,start,_))=self.reaction{kind.apply(&mut p,(now.saturating_duration_since(start).as_secs_f64()*self.speed())%kind.duration());}
        if let Some((v,start,success))=self.celebration{
            let t=now.saturating_duration_since(start).as_secs_f64()*self.speed();
            if success{model::celebration(&mut p,t,v);}else{
                let u=(t/0.8).clamp(0.,1.);p.roll+=0.24*(std::f64::consts::TAU*3.*u).sin()*(std::f64::consts::PI*u).sin();
                p.blink=model::blink(u,0.5,0.25);
            }
        }
        if let Some(test)=self.preview{
            if let Some(start)=test.started{
                let t=now.saturating_duration_since(start).as_secs_f64()*self.speed();
                test.kind.apply(&mut p,t.min(test.kind.duration()),test.variant);
            }
        }
        if let Some(start)=self.idle_blink{
            let t=now.saturating_duration_since(start).as_secs_f64()*self.speed();p.blink=model::blink(t,0.115,0.115);
        }
        p.look=((self.gaze_pose.0/0.49).clamp(-1.,1.),(self.gaze_pose.1/0.34).clamp(-1.,1.));
        if self.reaction.is_some() || now<self.act_until {
            p.yaw=p.yaw*0.28+self.gaze_pose.0;
            p.pitch=p.pitch*0.32+self.gaze_pose.1;
        }else{p.yaw+=self.gaze_pose.0;p.pitch+=self.gaze_pose.1;}
        self.play.look(&mut p,now,self.speed());
        if self.menu_progress>0.01{
            let t=now.saturating_duration_since(self.started).as_secs_f64()*self.speed();
            p.lift+=2.8*(t*2.35).sin()*self.menu_progress;
            p.roll+=0.08*(t*1.7).sin()*self.menu_progress;
        }
        let menu=settings::smooth(self.menu_progress);
        p.yaw=p.yaw*(1.-menu)+0.37*menu;p.pitch=p.pitch*(1.-menu)-0.055*menu;p.roll*=1.-0.45*menu;
        p
    }
    fn bubble(&self, now:Instant)->f64{
        if self.reply.is_empty(){return 0.0}
        if let Some(t)=self.closing {return 1.0-(now.saturating_duration_since(t).as_secs_f64()*self.prefs.ui_speed()/CLOSE).clamp(0.,1.)}
        (now.saturating_duration_since(self.opened).as_secs_f64()*self.prefs.ui_speed()/OPEN).clamp(0.,1.)
    }
}
unsafe fn color(c:P,v:[f64;4]){cairo_set_source_rgba(c,v[0],v[1],v[2],v[3])}
unsafe fn rounded(c:P,x:f64,y:f64,w:f64,h:f64,r:f64){
    let r=r.min(w/2.0).min(h/2.0).max(0.0); let a=std::f64::consts::PI;
    cairo_new_sub_path(c);cairo_arc(c,x+w-r,y+r,r,-a/2.0,0.0);cairo_arc(c,x+w-r,y+h-r,r,0.0,a/2.0);
    cairo_arc(c,x+r,y+h-r,r,a/2.0,a);cairo_arc(c,x+r,y+r,r,a,1.5*a);cairo_close_path(c);
}
fn tint(p:Prefs,base:f64,mix:f64,a:f64)->[f64;4]{let t=p.tint();[base+t[0]*mix,base+t[1]*mix,base+t[2]*mix,a]}
unsafe fn panel(c:P,x:f64,y:f64,w:f64,h:f64,r:f64,p:Prefs){
    island::surface(c,x,y,w,h,r,p);
}
unsafe fn layout(c:P,text:&str,size:f64,width:Option<i32>,max_height:Option<i32>)->P{
    let l=pango_cairo_create_layout(c);let f=pango_font_description_from_string(cs("Sans Medium").as_ptr());
    pango_font_description_set_absolute_size(f,size*S as f64);pango_layout_set_font_description(l,f);pango_font_description_free(f);
    pango_layout_set_text(l,cs(text).as_ptr(),-1);
    if let Some(w)=width{pango_layout_set_width(l,w*S);pango_layout_set_wrap(l,2)}
    if let Some(h)=max_height{pango_layout_set_height(l,h*S);pango_layout_set_ellipsize(l,3)}
    pango_layout_set_spacing(l,2*S); l
}
unsafe fn measure(l:P)->(i32,i32){let(mut w,mut h)=(0,0);pango_layout_get_pixel_size(l,&mut w,&mut h);(w,h)}
unsafe fn show(c:P,l:P,x:f64,y:f64,alpha:f64){cairo_move_to(c,x,y);color(c,[0.96,0.94,1.,alpha]);pango_cairo_show_layout(c,l);}
unsafe fn label(c:P,text:&str,size:f64,x:f64,y:f64,alpha:f64){
    let l=layout(c,text,size,None,None);show(c,l,x,y,alpha);g_object_unref(l);
}
unsafe fn dot(c:P,x:f64,y:f64,r:f64,rgba:[f64;4]){
    cairo_new_path(c);cairo_arc(c,x,y,r,0.,std::f64::consts::TAU);color(c,rgba);cairo_fill(c);
}
unsafe fn toggle(c:P,x:f64,y:f64,on:bool,a:f64,p:Prefs){
    rounded(c,x,y,36.,20.,10.);
    color(c,if on{tint(p,0.10,0.85,a)}else{tint(p,0.20,0.10,a)});cairo_fill(c);
    dot(c,x+(if on{26.}else{10.}),y+10.,7.1,[0.97,0.95,1.,a]);
}
unsafe fn volume_track(c:P,p:Prefs,x:f64,y:f64,w:f64,a:f64){
    let f=p.volume as f64/100.;
    rounded(c,x,y-2.,w,4.,2.);color(c,[1.,1.,1.,0.17*a]);cairo_fill(c);
    if f>0.{rounded(c,x,y-2.,w*f,4.,2.);color(c,tint(p,0.2,0.85,a));cairo_fill(c);}
    dot(c,x+w*f,y,5.3,[0.98,0.96,1.,a]);
}
unsafe fn menu(c:P,st:&State,right:f64,top:f64,f:motion::Frame){
    let e=settings::smooth(f.menu);
    let size=st.prefs.size() as f64;let (width,height)=settings::dimensions(f.menu,size);
    let x=right-width;let radius=size*0.5*(1.-e)+26.*e;
    panel(c,x,top,width,height,radius,st.prefs);
    // Keep controls inside the growing rounded surface.
    cairo_save(c);rounded(c,x,top,width,height,radius);cairo_clip(c);
    let left=right-MENU_W as f64;
    // Fade labels once the avatar has moved out of their column.
    let a=settings::smooth((f.menu-0.62)/0.36);
    if a>0.001{
        rounded(c,left+11.,top+11.,98.,398.,19.);color(c,tint(st.prefs,0.06,0.13,0.44*a));cairo_fill(c);

        if st.edit_anchor.is_none() && !chat_page_pending(st){
            studio::expand_icon(c,left+286.,top+22.,a);
        }
        dot(c,left+317.,top+22.,11.,[1.,1.,1.,0.08*a]);
        let voice_page=st.voice.page&&st.edit_anchor.is_none();
        let chat_page=!voice_page&&st.chat.as_ref().map(|ch|ch.page).unwrap_or(false)&&st.edit_anchor.is_none();
        label(c,if voice_page{"Голосовой ввод"}else if chat_page{"Пикс"}else if st.edit_anchor.is_some(){"Редактирование"}else{"Настройки"},15.,left+123.,top+14.,a);
        let x1=left+317.;let y1=top+22.;color(c,[0.78,0.74,0.85,a]);cairo_set_line_width(c,1.8);
        cairo_move_to(c,x1-4.,y1-4.);cairo_line_to(c,x1+4.,y1+4.);
        cairo_move_to(c,x1+4.,y1-4.);cairo_line_to(c,x1-4.,y1+4.);cairo_stroke(c);
        if st.edit_anchor.is_none(){
            label(c,&format!("Звук  {}%",st.prefs.volume),11.,left+23.,top+73.,a);
            volume_track(c,st.prefs,left+23.,top+102.,74.,a);
            label(c,"Микрофон",11.,left+23.,top+267.,a);
            toggle(c,left+44.,top+286.,st.prefs.voice_input,a,st.prefs);
            rounded(c,left+20.,top+318.,80.,29.,9.);color(c,tint(st.prefs,0.10,0.34,a));cairo_fill(c);
            label(c,if voice_page{"Назад"}else{"Диктовка"},11.,left+27.,top+326.,a);
            if st.voice.listening{
                for i in 0..11{
                    let lit=i==0 || i as f64<=f.level*10.;
                    rounded(c,left+26.+6.*i as f64,top+360.,4.,8.,2.);
                    color(c,if lit{[1.,0.78,0.10,a]}else{[1.,1.,1.,0.12*a]});cairo_fill(c);
                }
            }
        }
        if let Some(ch)=st.chat.as_ref(){
            if st.edit_anchor.is_none()&&!voice_page{
                rounded(c,left+20.,top+32.,80.,29.,9.);color(c,tint(st.prefs,0.10,0.34,a));cairo_fill(c);
                label(c,if chat_page{"Настройки"}else{"Чат"},11.,left+28.,top+40.,a);
            }
            if chat_page{
                let l=layout(c,&ch.model,10.,Some(190),Some(18));show(c,l,left+123.,top+39.,a*0.68);g_object_unref(l);
                if let Some(ref proposal)=ch.pending{
                    label(c,"Разрешить действие?",13.,left+123.,top+70.,a);
                    let l=layout(c,proposal,12.,Some(191),Some(244));show(c,l,left+127.,top+96.,a);g_object_unref(l);
                    for (x,name) in [(123.,"Отмена"),(226.,"Разрешить")]{
                        rounded(c,left+x,top+365.,97.,34.,9.);color(c,tint(st.prefs,0.12,if x>200.{0.75}else{0.25},a));cairo_fill(c);
                        label(c,name,12.,left+x+9.,top+374.,a);
                    }
                }else{
                    if let Some((q,r))=ch.entries.get(ch.selected){
                        rounded(c,left+123.,top+68.,200.,70.,10.);color(c,tint(st.prefs,0.10,0.35,a));cairo_fill(c);
                        let l=layout(c,q,12.,Some(184),Some(54));show(c,l,left+131.,top+77.,a);g_object_unref(l);
                        let l=layout(c,r,12.,Some(191),Some(145));show(c,l,left+127.,top+153.,a);g_object_unref(l);
                        label(c,&format!("‹   {} / {}   ›",ch.selected+1,ch.entries.len()),11.,left+166.,top+301.,a*0.8);
                    }else{
                        let l=layout(c,"Привет! Что будем делать?",14.,Some(186),None);show(c,l,left+127.,top+92.,a);g_object_unref(l);
                    }
                    if ch.vision{label(c,"Снимок экрана",11.,left+123.,top+327.,a);toggle(c,left+286.,top+322.,ch.capture,a,st.prefs);}
                    rounded(c,left+123.,top+347.,200.,35.,9.);color(c,tint(st.prefs,0.10,0.26,a));cairo_fill(c);
                    rounded(c,left+123.,top+386.,200.,27.,8.);color(c,tint(st.prefs,0.10,0.64,a));cairo_fill(c);
                    label(c,"Отправить  ↵",12.,left+178.,top+391.,a);
                }
            }
        }
        if voice_page{
            let chatgpt=st.chat.is_none();
            let l=layout(c,&st.voice.status,12.,Some(200),Some(58));show(c,l,left+123.,top+48.,a);g_object_unref(l);
            if chatgpt{
                label(c,if st.voice.connected{"ChatGPT подключён"}else{"ChatGPT не подключён"},11.,left+123.,top+108.,a);
                label(c,"Вся речь → чат",11.,left+123.,top+131.,a);
                toggle(c,left+286.,top+128.,st.voice.auto_send,a,st.prefs);
            }
            rounded(c,left+123.,top+if chatgpt{156.}else{135.},200.,if chatgpt{148.}else{208.},10.);color(c,tint(st.prefs,0.10,0.26,a));cairo_fill(c);
            let draft=if chatgpt&&st.voice.help{
                "1. В терминале запусти pixs voice-browser-setup.\n2. Загрузи расширение по инструкции.\n3. Открой диалог и нажми Pixs Voice один раз."
            }else if !st.voice.draft.is_empty(){&st.voice.draft}
            else if chatgpt&&st.voice.connected&&st.voice.auto_send{"Каждая фраза после паузы уйдёт в выбранный чат. Фоновые разговоры тоже."}
            else if chatgpt&&st.voice.connected{"Скажи «Пикс, привет». Фразы без имени остаются здесь, их можно отправить кнопкой."}
            else if chatgpt{"Диктовка работает локально. Для ответа ChatGPT подключи вкладку через Pixs Voice."}
            else{"Скажи фразу и сделай паузу. Нажми «В чат», чтобы проверить текст."};
            let l=layout(c,draft,12.,Some(182),Some(if chatgpt{128}else{188}));show(c,l,left+132.,top+if chatgpt{166.}else{145.},a);g_object_unref(l);
            if chatgpt{
                rounded(c,left+123.,top+316.,200.,34.,9.);color(c,tint(st.prefs,0.12,if st.voice.connected{0.75}else{0.25},a));cairo_fill(c);
                let caption=if st.voice.connected{"Отправить в ChatGPT"}else if st.voice.help{"Вернуться к тексту"}else{"Как подключить чат?"};
                label(c,caption,12.,left+149.,top+326.,a);
            }
            for (bx,name) in [(123.,"Очистить"),(226.,if st.chat.is_some(){"В чат"}else{"Копировать"})]{
                rounded(c,left+bx,top+365.,97.,34.,9.);color(c,tint(st.prefs,0.12,if bx>200.{0.75}else{0.25},a));cairo_fill(c);
                label(c,name,12.,left+bx+9.,top+374.,a);
            }
        }else if chat_page {
        }else if st.edit_anchor.is_some(){
            label(c,"Размер",13.,left+123.,top+49.,a);
            label(c,&format!("{} px",st.prefs.size()),12.,left+278.,top+49.,a);
            rounded(c,left+132.,top+92.,180.,4.,2.);color(c,tint(st.prefs,0.15,0.35,a));cairo_fill(c);
            for i in 0..5{dot(c,left+132.+45.*i as f64,top+94.,if i==st.prefs.size_index{7.}else{3.},tint(st.prefs,0.35,0.60,a));}
            label(c,"Положение на экране",13.,left+123.,top+127.,a);
            rounded(c,left+125.,top+155.,198.,115.,8.);color(c,tint(st.prefs,0.055,0.13,a));cairo_fill_preserve(c);
            color(c,tint(st.prefs,0.20,0.55,a));cairo_set_line_width(c,1.);cairo_stroke(c);
            dot(c,left+125.+198.*st.prefs.pos_x as f64/1000.,top+155.+115.*st.prefs.pos_y as f64/1000.,6.,tint(st.prefs,0.25,0.72,a));
            for (i,(name,value)) in [
                ("Цвет Пикса",settings::PALETTE_NAMES[st.prefs.palette]),
                ("Цвет меню",settings::MENU_COLORS[st.prefs.menu_color]),
                ("Сброс","Размер и позиция"),
                ("Готово","")
            ].iter().enumerate(){
                let y=top+[290.,322.,355.,386.][i];
                rounded(c,left+123.,y,200.,27.,8.);color(c,tint(st.prefs,0.10,0.30,0.95*a));cairo_fill(c);
                label(c,name,11.,left+131.,y+6.,a);label(c,value,10.,left+218.,y+7.,a);
            }
            if st.prefs.needs_wallpaper()&&st.prefs.wallpaper.is_none(){label(c,"Обои не найдены",10.,left+20.,top+340.,a);}
        }else{
        rounded(c,left+123.,top+42.,200.,30.,8.);color(c,tint(st.prefs,0.10,0.32,0.95*a));cairo_fill(c);
        label(c,"Размер и положение",12.,left+134.,top+49.,a);
        label(c,"›",17.,left+303.,top+44.,a);
        label(c,"Автоуведомления",13.,left+123.,top+81.,a);
        toggle(c,left+288.,top+78.,st.prefs.auto_notify,a,st.prefs);
        let portal=std::env::var("PIXS_BACKEND").as_deref()==Ok("portal");
        label(c,if portal{"Взгляд: Hyprland"}else{"Следить за мышью"},13.,left+123.,top+113.,if portal{a*0.55}else{a});
        toggle(c,left+288.,top+110.,st.prefs.follow_cursor&&!portal,if portal{a*0.55}else{a},st.prefs);
        st.controls.paint(c,left,top,st.prefs,a);
        }
        if let Some(drawer)=&st.drawer{drawer.draw(c,left,top,st.prefs,f.drawer);}
        if st.save_failed{label(c,"Не сохранено",10.,left+22.,top+373.,a);}
    }
    let cx=(right-size/2.)*(1.-e)+(left+60.)*e;
    let cy=top+(size*0.53)*(1.-e)+192.*e;
    model::draw(c,cx,cy,size*0.348*(1.-e)+35.3*e,f.pose(st),st.prefs);
    cairo_restore(c);
    if st.voice.listening{
        let px=(right-size-15.)*(1.-e)+(left+25.)*e;
        let py=top+size*0.5*(1.-e)+232.*e;
        motion::mic(c,px,py,f.level,1.);
    }
}
extern "C" fn draw(_:P,c:P,w:c_int,h:c_int,data:P){
    unsafe{
        let st=&mut *(data as *mut State);let now=Instant::now();
        // GTK3 app-paintable ARGB surface: preserve explicitly transparent pixels.
        cairo_set_operator(c,1); // SOURCE
        color(c,[0.,0.,0.,0.]); cairo_paint(c);
        cairo_set_operator(c,2); // OVER
        let live=now<st.act_until && !st.activity.is_empty();
        let status=layout(c,&st.activity,12.0,Some(203),Some(21));
        let (sw,sh)=measure(status);let sz=st.prefs.size() as f64;
        let (ix,iy,mx,my)=st.positions(w,h);
        let (ix,iy,mx,my)=(ix as f64,iy as f64,mx as f64,my as f64);
        let cx=ix+sz/2.;let top=iy;
        let leftward=cx>=w as f64/2.;
        let available=if leftward{ix+sz}else{w as f64-ix};
        st.width_target=if live{(sw as f64+sz+13.).clamp(sz,300_f64.min(available).max(sz))}else{sz};

        let frame=motion::Frame::new(st,now);
        let previous=frame.recent(st.prev_frame.replace(frame));
        // A single UI pass. The GLES renderer integrates the model shutter.
        let f=frame;
        let pill_x=if leftward{ix+sz-f.width}else{ix};
        let mut pose=f.pose(st);
        let top=top-pose.lift.clamp(-(h as f64-top-sz-1.).max(0.),(top-1.).max(0.));
        pose.lift=0.;
        let mut v=st.bubble(now);
        let mut reply=st.reply.as_str();
        if let Some(Preview{kind:TestKind::Drop,started:Some(start),..})=st.preview {
            let time=now.saturating_duration_since(start).as_secs_f64()*st.prefs.ui_speed();
            v=(time/OPEN).min((TestKind::Drop.duration()-time)/CLOSE).clamp(0.,1.);
            reply="Так выглядит уведомление";
        }
        if v>0.001 && f.menu<0.02{
            let last=previous.filter(|p|p.menu<0.02&&v<0.999&&st.preview.is_none());
            let area=((cx-158.).clamp(0.,w as f64-316.),(iy-385.).max(0.),316.,sz+770.);
            motion::expose(c,frame,last,area,|sample|{
                let phase=if st.preview.is_some(){v}else{st.bubble(sample.time)};
                island::drop_card(c,st,reply,phase,cx,iy,top,sz,w as f64,h as f64);
            });
        }

        let spring=if let Some(Preview{kind:TestKind::Spring,started:Some(start),..})=st.preview {
            Some(play::demo(now.saturating_duration_since(start).as_secs_f64()*st.speed(),cx,top+sz*0.5))
        }else{st.play.sample(now,st.speed()).map(|(_,t)|(f.offset,t))};
        if st.studio.open && st.menu_open && st.idle(now) {
            let (x,y,_)=f.view;
            cairo_save(c);cairo_translate(c,x as f64,y as f64);
            studio::paint(c,st,f);cairo_restore(c);
        }else if let Some((offset,t))=spring{
            play::draw(c,st,f,cx,top+sz*0.5,sz,offset,t);
        }else{
            if f.menu>0.{
                let e=settings::smooth(f.menu);
                let right=(ix+sz)*(1.-e)+(mx+MENU_W as f64)*e;
                let top=iy*(1.-e)+my*e;
                menu(c,st,right,top,f);
            }else{
                panel(c,pill_x,top,f.width,sz,sz/2.,st.prefs);
                model::draw(c,cx,top+sz*0.53,sz*0.348,pose,st.prefs);
                if st.voice.listening{motion::badge(c,f,pill_x,pill_x+f.width,top+sz/2.,sz,w as f64,h as f64);}
                if f.width>sz+11.{
                    let tx=if leftward{pill_x+9.}else{ix+sz+5.};
                    cairo_save(c);rounded(c,tx,top+2.,(f.width-sz-11.).max(1.),sz-4.,5.);cairo_clip(c);
                    show(c,status,tx+2.,top+(sz-sh as f64)/2.,((f.width-sz-11.)/30.).clamp(0.,1.));cairo_restore(c);
                }
            }
        }
        if st.edit_anchor.is_some() && st.menu_open && (ix+sz<=mx||ix>=mx+MENU_W as f64||iy+sz<=my||iy>=my+MENU_H as f64){
            panel(c,ix,iy,sz,sz,sz/2.,st.prefs);
            model::software(c,cx,iy+sz*0.53,sz*0.348,Pose::neutral(),st.prefs);
        }
        g_object_unref(status);
        let (px,py)=st.cursor;
        let mut x=px*w as f64/W as f64;
        let mut y=py*h as f64/H as f64;
        // Follow the animation, never the compositor's input-window map event.
        if st.idle(now) {
            let park=|ax:f64,ay:f64,aw:f64,ah:f64|{
                if x>=ax-16. && x<=ax+aw+16. && y>=ay-18. && y<=ay+ah+18. {
                    (if ax>40.{ax-9.}else{ax+aw+23.},ay+ah*0.5)
                }else{(x,y)}
            };
            let start=park(ix,iy,sz,sz);
            let end=if st.studio.open{
                let (x,y,w,h)=st.studio.view();park(x as f64,y as f64,w as f64,h as f64)
            }else{park(mx,my,MENU_W as f64,MENU_H as f64)};
            let e=settings::smooth(f.menu);
            x=start.0+(end.0-start.0)*e;
            y=start.1+(end.1-start.1)*e;
        }
        // A short exposure only for real motion, never across a parked cursor jump.
        let trail=previous.filter(|p|{
            let d=(p.cursor.0-px).hypot(p.cursor.1-py);
            d>0.3 && d<92. && x==px*w as f64/W as f64 && y==py*h as f64/H as f64
        });
        motion::expose(c,frame,trail,(x-140.,y-140.,280.,280.),|sample|{
            let x=x+(sample.cursor.0-px)*w as f64/W as f64;
            let y=y+(sample.cursor.1-py)*h as f64/H as f64;
        // Flip the silhouette at the last pixels so the hotspot stays exact.
        cairo_save(c);cairo_translate(c,x,y);
        cairo_scale(c,if x>=16.{-1.}else{1.},if y>h as f64-17.{-1.}else{1.});
        island::arrow(c,0.,0.,st.prefs);
        cairo_restore(c);
        });
        let active=st.menu_open||f.menu>0.||st.preview.is_some()||st.reaction.is_some()
            ||st.celebration.is_some()||st.play.active()||live;
        st.pacer.painted(Instant::now(),active);
    }
}
// GTK3 is the same input-shaping path as the original known-working AI Cursor.
// Set BOTH pass-through and empty input region, immediately on realize, on map,
// and after subsequent compositor updates. The layer never accepts keyboard focus.
unsafe fn passthrough(widget:P)->bool {
    let win=gtk_widget_get_window(widget);
    if win.is_null(){return false}
    let region=cairo_region_create();
    if region.is_null(){return false}
    gdk_window_input_shape_combine_region(win,region,0,0);
    gdk_window_set_pass_through(win,1);
    gdk_window_set_opaque_region(win,region);
    cairo_region_destroy(region);
    gdk_window_get_pass_through(win)!=0
}
// The drawing surface stays permanently pass-through. Launcher and settings
// receive input through independent transparent, fixed-size layer
// windows, with default input regions and a real GtkEventBox child. They never
// call GDK pass-through or shape APIs: those caused unreliable click targets.
unsafe fn hide(w:P){if gtk_widget_get_visible(w)!=0{gtk_widget_hide(w);}}
unsafe fn update_surfaces(st:&mut State,now:Instant)->bool{
    let idle=st.idle(now);
    let sz=st.prefs.size();
    let (w,h)=expected_size();
    let(x,y,mx,my)=st.positions(w,h);
    let geometry=(sz,x,y,mx,my);
    if st.geometry!=Some(geometry){
        let old=st.geometry;
        if old.map(|g|(g.0,g.1,g.2))!=Some((sz,x,y)){
            hide(st.launcher);
            gtk_widget_set_size_request(st.launcher_box,sz,sz);
            gtk_window_set_default_size(st.launcher,sz,sz);gtk_window_resize(st.launcher,sz,sz);
            gtk_layer_set_margin(st.launcher,1,w-x-sz);gtk_layer_set_margin(st.launcher,2,y);
        }
        st.geometry=Some(geometry);st.surfaces_changed=now;
    }
    let rect=if st.studio.open{st.studio.rect}else{(mx,my,MENU_W,MENU_H)};
    let (ax,ay,mw,mh)=rect;
    if st.studio.applied!=Some(rect){
        hide(st.menu_window);
        gtk_widget_set_size_request(st.menu_box,mw,mh);
        gtk_window_set_default_size(st.menu_window,mw,mh);gtk_window_resize(st.menu_window,mw,mh);
        gtk_layer_set_margin(st.menu_window,1,w-ax-mw);gtk_layer_set_margin(st.menu_window,2,ay);
        st.studio.applied=Some(rect);st.surfaces_changed=now;
    }
    let launcher=idle&&!st.menu_open&&st.menu_progress<=0.001&&(st.width-sz as f64).abs()<=0.15;
    let expanded=idle&&st.menu_open&&st.menu_progress>=1.;
    if !launcher{hide(st.launcher);}
    if !expanded{hide(st.menu_window);}
    if launcher&&gtk_widget_get_visible(st.launcher)==0{gtk_widget_show_all(st.launcher);st.surfaces_changed=now;}
    if expanded&&gtk_widget_get_visible(st.menu_window)==0{gtk_widget_show_all(st.menu_window);st.surfaces_changed=now;}
    if let Some(ch)=st.chat.as_ref(){
        let show=expanded&&!st.studio.open&&!st.voice.page&&ch.page&&st.edit_anchor.is_none()&&!ch.busy&&ch.pending.is_none();
        if show&&gtk_widget_get_visible(ch.entry)==0{
            gtk_layer_set_keyboard_mode(st.menu_window,2);gtk_window_set_accept_focus(st.menu_window,1);
            gtk_widget_show(ch.entry);
        }else if !show&&gtk_widget_get_visible(ch.entry)!=0{
            gtk_window_set_focus(st.menu_window,ptr::null_mut());gtk_widget_hide(ch.entry);
            gtk_layer_set_keyboard_mode(st.menu_window,0);gtk_window_set_accept_focus(st.menu_window,0);
        }
    }
    // No interactive surface is ever as large as the desktop.
    for (win,w,h) in [(st.launcher,sz,sz),(st.menu_window,mw,mh)]{
        if gtk_widget_get_mapped(win)!=0 {
            let aw=gtk_widget_get_allocated_width(win);let ah=gtk_widget_get_allocated_height(win);
            if (win==st.launcher&&(aw>72||ah>72))||aw>1200||ah>800||((aw!=w||ah!=h)&&now.saturating_duration_since(st.surfaces_changed)>Duration::from_secs(1)){
                hide(win);return false
            }
        }
    }
    true
}
extern "C" fn small_draw(widget:P,c:P,data:P)->B{unsafe{
    // One canvas owns all menu pixels. Mapping this input layer can no
    // longer replay the compositor's pop-in on an already open panel.
    let st=&*(data as *const State);
    cairo_set_operator(c,1);color(c,[0.,0.,0.,0.]);cairo_paint(c);cairo_set_operator(c,2);
    if widget==st.menu_box && !st.studio.open &&
        st.chat.as_ref().is_some_and(|ch|gtk_widget_get_visible(ch.entry)!=0) {0}else{1}
}}
// SIGUSR1 is a local-only convenience to open settings if the compositor
// rejects pointer input. It never grants any additional remote operations.
extern "C" fn open_settings_signal(data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    if st.ready&&st.idle(Instant::now())&&!st.play.active(){
        st.edit_anchor=None;st.menu_open=!st.menu_open;hide(st.launcher);hide(st.menu_window);gtk_widget_queue_draw(st.window);
    }
}1}
extern "C" fn launcher_press(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);let mut button=0;
    if !st.ready||!st.idle(Instant::now())||st.play.active()||gdk_event_get_button(event,&mut button)==0{return 0}
    if button==3{
        let(mut x,mut y)=(0.,0.);
        if gdk_event_get_coords(event,&mut x,&mut y)==0{return 0}
        let r=st.prefs.size() as f64/2.;
        if (x-r).hypot(y-r)>r{return 0}
        st.play.start((x,y),Instant::now());st.idle_blink=None;
        gtk_widget_queue_draw(st.window);gtk_widget_queue_draw(st.launcher);
        return 1
    }
    if button!=1{return 0}
    sfx::emit(Cue::Open,st.prefs.volume);
    st.edit_anchor=None;st.menu_open=true;hide(st.launcher);gtk_widget_queue_draw(st.window);
}1}
unsafe fn chat_submit(st:&mut State){
    if let Some(ch)=st.chat.as_mut(){
        if ch.busy||ch.pending.is_some()||!ch.page||st.voice.page{return}
        let raw=gtk_entry_get_text(ch.entry);if raw.is_null(){return}
        let question=CStr::from_ptr(raw).to_string_lossy().trim().to_string();
        if question.is_empty()||question.chars().count()>600{return}
        if ch.send(&format!("ASK {} {}",if ch.capture{1}else{0},hex(&question))){
            ch.remember(question);ch.busy=true;ch.capture=false;gtk_entry_set_text(ch.entry,cs("").as_ptr());
            st.menu_open=false;st.activity="Думаю…".into();st.act_until=Instant::now()+Duration::from_secs(122);
            hide(st.menu_window);
        }
    }
}
extern "C" fn chat_activate(_:P,data:P){unsafe{chat_submit(&mut *(data as *mut State));}}
fn chat_page_pending(st:&State)->bool{st.chat.as_ref().is_some_and(|ch|ch.pending.is_some())}
extern "C" fn menu_press(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    if !st.ready||!st.idle(Instant::now()){return 0}
    let(mut x,mut y,mut button)=(0.,0.,0);
    if gdk_event_get_button(event,&mut button)==0||gdk_event_get_coords(event,&mut x,&mut y)==0{return 0}
    if st.studio.open{return studio::press(st,x,y,button)}
    if button==1 && st.edit_anchor.is_none() && (15.0..106.).contains(&x) && (89.0..118.).contains(&y){
        st.studio.volume(x,y,&mut st.prefs);
        gtk_widget_queue_draw(st.window);return 1
    }
    if button==1 && x>=305. && y<=40. {sfx::emit(Cue::Close,st.prefs.volume);}
    if (x-60.).hypot(y-192.)<49. && st.edit_anchor.is_none(){
        st.studio.spin(x,y,button);gtk_widget_queue_draw(st.window);return 1
    }
    if button!=1{return 0}
    if st.drawer.is_none() && st.edit_anchor.is_none() && !chat_page_pending(st)
        && (x-286.).hypot(y-22.)<=15. {
        st.studio.expand();gtk_widget_queue_draw(st.window);return 1
    }
    if let Some(drawer)=st.drawer.as_ref(){
        if drawer.closing||drawer.progress<0.98{return 1}
        let page=drawer.page;
        if x<119.||y<46.{
            st.drawer.as_mut().unwrap().closing=true;
        }else if let Some(index)=page.hit(x,y){
            if page==Page::Tests{
                let name=settings::TESTS.iter().map(|t|t.0).chain(["drag","drop","spring"]).nth(index);
                if let Some(kind)=name.and_then(TestKind::parse){
                    st.drawer=None;
                    if st.begin_preview(kind,Instant::now()){hide(st.menu_window);hide(st.launcher);}
                }
            }else{
                page.set(&mut st.prefs,index);st.save_prefs();
                st.drawer.as_mut().unwrap().closing=true;
            }
        }
        gtk_widget_queue_draw(st.window);
        return 1
    }
    if st.edit_anchor.is_none(){
        if x>=20.&&x<=100.&&y>=258.&&y<=310.{
            st.prefs.voice_input=!st.prefs.voice_input;
            if st.prefs.voice_input {st.voice.failed=false;st.voice.page=true;}
            else {st.voice.stop();}
            st.save_prefs();gtk_widget_queue_draw(st.window);return 1
        }
        if x>=20.&&x<=100.&&y>=318.&&y<=347.{
            st.voice.page=!st.voice.page;gtk_widget_queue_draw(st.window);return 1
        }
        if st.voice.page{
            if x>=305.&&y<=40.{st.menu_open=false;hide(st.menu_window);}
            else if st.chat.is_none()&&x>=123.&&x<=323.&&y>=125.&&y<=151.{st.voice.toggle_auto();}
            else if st.chat.is_none()&&x>=123.&&x<=323.&&y>=316.&&y<=350.{
                if st.voice.connected{st.voice.send_draft();}else{st.voice.help=!st.voice.help;}
            }
            else if y>=365.&&y<=399.&&x>=123.&&x<=323.{
                if x<220.{st.voice.draft.clear();}
                else if !st.voice.draft.is_empty(){
                    if let Some(ch)=st.chat.as_mut(){
                        if !ch.busy&&ch.pending.is_none(){
                            let raw=gtk_entry_get_text(ch.entry);
                            let old=if raw.is_null(){String::new()}else{CStr::from_ptr(raw).to_string_lossy().into_owned()};
                            let text=format!("{} {}",old,st.voice.draft).trim().to_string();
                            if text.chars().count()<=600{gtk_entry_set_text(ch.entry,cs(&text).as_ptr());ch.page=true;st.voice.page=false;st.voice.draft.clear();}
                            else{st.voice.status="Очисти поле чата: лимит 600 символов".into();}
                        }
                    }else{
                        let clipboard=gtk_clipboard_get(gdk_atom_intern_static_string(b"CLIPBOARD\0".as_ptr() as *const c_char));
                        if !clipboard.is_null(){gtk_clipboard_set_text(clipboard,cs(&st.voice.draft).as_ptr(),-1);st.voice.status="Скопировано".into();}
                    }
                }
            }
            gtk_widget_queue_draw(st.window);return 1
        }
    }
    if let Some(ch)=st.chat.as_mut(){
        if st.edit_anchor.is_none(){
            if x>=20.&&x<=100.&&y>=32.&&y<=61.{ch.page=!ch.page;gtk_widget_queue_draw(st.window);return 1}
            if ch.page{
                if x>=305.&&y<=40.{st.menu_open=false;hide(st.menu_window);}
                else if ch.pending.is_some()&&y>=365.&&y<=399.&&x>=123.&&x<=323.{
                    if ch.send(if x>=226.{"APPROVE"}else{"REJECT"}){ch.pending=None;ch.busy=true;st.menu_open=false;st.activity="Выполняю…".into();st.act_until=Instant::now()+Duration::from_secs(30);hide(st.menu_window);}
                }else if ch.pending.is_none(){
                    if y>=298.&&y<=320.&&x>=123.&&x<=323.&&!ch.entries.is_empty(){
                        if x<220.{ch.selected=ch.selected.saturating_sub(1)}else{ch.selected=(ch.selected+1).min(ch.entries.len()-1)}
                    }else if ch.vision&&y>=321.&&y<=344.&&x>=123.&&x<=323.{ch.capture=!ch.capture;}
                    else if y>=386.&&y<=413.&&x>=123.&&x<=323.{chat_submit(st);}
                    else if y>=347.&&y<=382.&&x>=123.&&x<=323.{return 0}
                }
                gtk_widget_queue_draw(st.window);return 1
            }
        }
    }
    match if st.edit_anchor.is_some(){settings::edit_hit(x,y)}else{settings::hit(x,y,1.,true)}{
        Hit::Close=>{st.edit_anchor=None;st.menu_open=false;hide(st.menu_window);}
        Hit::Edit=>{let(w,h)=expected_size();let(_,_,mx,my)=st.positions(w,h);st.edit_anchor=Some((mx,my));}
        Hit::Back=>{st.edit_anchor=None;}
        Hit::Size(n)=>{st.prefs.size_index=n;st.width_target=st.prefs.size() as f64;st.width=st.width_target;st.velocity=0.;st.save_prefs();}
        Hit::Position(x,y)=>{st.prefs.pos_x=x;st.prefs.pos_y=y;st.save_prefs();}
        Hit::Reset=>{st.prefs.size_index=0;st.prefs.pos_x=1000;st.prefs.pos_y=0;st.width_target=34.;st.width=34.;st.velocity=0.;st.save_prefs();}
        Hit::Notify=>{st.prefs.auto_notify=!st.prefs.auto_notify;st.save_prefs();}
        Hit::Follow=>{if std::env::var("PIXS_BACKEND").as_deref()!=Ok("portal"){st.prefs.follow_cursor=!st.prefs.follow_cursor;st.save_prefs();}}
        Hit::Shape=>st.drawer=Some(Drawer::new(Page::Shape)),
        Hit::Eyes=>st.drawer=Some(Drawer::new(Page::Eyes)),
        Hit::Palette=>st.drawer=Some(Drawer::new(Page::Palette)),
        Hit::Accessory=>st.drawer=Some(Drawer::new(Page::Accessory)),
        Hit::MenuColor=>st.drawer=Some(Drawer::new(Page::MenuColor)),
        Hit::Tests=>st.drawer=Some(Drawer::new(Page::Tests)),
        Hit::UiSpeed(n)=>{st.prefs.ui_index=n;st.save_prefs();}
        Hit::Speed(n)=>{st.prefs.speed_index=n;st.save_prefs();}
        Hit::Drop=>{if st.begin_preview(TestKind::Drop,Instant::now()){hide(st.menu_window);hide(st.launcher);}}
        _=>return 1,
    }
    gtk_widget_queue_draw(st.window);
}1}
unsafe fn small_window(visual:P,w:i32,h:i32,name:&str,entry:P)->(P,P){
    let window=gtk_window_new(0);let eventbox=gtk_event_box_new();let child=gtk_drawing_area_new();
    gtk_widget_set_name(window,cs("pixs-overlay").as_ptr());gtk_window_set_title(window,cs(name).as_ptr());
    gtk_window_set_decorated(window,0);gtk_window_set_resizable(window,0);
    gtk_window_set_accept_focus(window,0);gtk_window_set_focus_on_map(window,0);
    gtk_widget_set_can_focus(window,0);gtk_widget_set_can_focus(eventbox,0);
    gtk_widget_set_visual(window,visual);gtk_widget_set_app_paintable(window,1);
    gtk_widget_set_app_paintable(eventbox,1);gtk_widget_set_app_paintable(child,1);
    gtk_widget_set_can_focus(child,0);
    gtk_window_set_default_size(window,w,h);gtk_widget_set_size_request(eventbox,w,h);
    gtk_layer_init_for_window(window);gtk_layer_set_namespace(window,cs(name).as_ptr());
    gtk_layer_set_layer(window,3);gtk_layer_set_keyboard_mode(window,0);gtk_layer_set_exclusive_zone(window,-1);
    gtk_layer_set_anchor(window,1,1);gtk_layer_set_anchor(window,2,1);
    gtk_layer_set_margin(window,1,MARGIN_RIGHT);gtk_layer_set_margin(window,2,MARGIN_TOP);
    gtk_event_box_set_visible_window(eventbox,1);gtk_event_box_set_above_child(eventbox,if entry.is_null(){1}else{0});
    gtk_widget_add_events(eventbox,1<<8);gtk_widget_add_events(window,1<<8);
    if entry.is_null(){gtk_container_add(eventbox,child);}
    else{
        let overlay=gtk_overlay_new();gtk_container_add(overlay,child);gtk_overlay_add_overlay(overlay,entry);
        gtk_widget_set_halign(entry,1);gtk_widget_set_valign(entry,1);
        gtk_widget_set_margin_start(entry,125);gtk_widget_set_margin_top(entry,349);
        gtk_widget_set_size_request(entry,196,31);gtk_widget_set_no_show_all(entry,1);
        gtk_container_add(eventbox,overlay);
    }
    gtk_container_add(window,eventbox);
    (window,eventbox)
}
extern "C" fn mapped(widget:P,_data:P){unsafe{passthrough(widget);}}
extern "C" fn draw_gtk3(widget:P,c:P,data:P)->B{
    unsafe{draw(widget,c,gtk_widget_get_allocated_width(widget),gtk_widget_get_allocated_height(widget),data);}
    1
}
extern "C" fn on_frame(_:P,clock:P,data:P)->B{unsafe{
    let stamp=gdk_frame_clock_get_frame_time(clock);
    let step=(&mut *(data as *mut State)).pacer.advance(stamp);
    if let Some(dt)=step {tick(data,dt)}else{1}
}}
// A covered/unmapped output may have no frame callbacks. Still service
// disconnects, timeouts and the INPUT_CLEAR handshake in that case.
extern "C" fn watchdog(data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    let elapsed=st.last.elapsed();
    if elapsed<Duration::from_millis(32){return 1}
    st.pacer.suspend();
    tick(data,elapsed.as_secs_f64().min(0.025))
}}
fn tick(data:P,dt:f64)->B{
    unsafe{
        let st=&mut *(data as *mut State);let now=Instant::now();
        let (expected_w,expected_h)=expected_size();
        if !st.ready {
            if gtk_widget_get_mapped(st.area)!=0 && gtk_widget_get_allocated_width(st.area)==expected_w
                && gtk_widget_get_allocated_height(st.area)==expected_h && passthrough(st.window)
                && gtk_widget_get_mapped(st.launcher)!=0
                && gtk_widget_get_allocated_width(st.launcher)==st.prefs.size() && gtk_widget_get_allocated_height(st.launcher)==st.prefs.size(){
                st.ready=true;st.input_check=now;println!("READY");let _=io::stdout().flush();
            }else if now.duration_since(st.started)>Duration::from_secs(8){
                eprintln!("Pixs: expected monitor-sized overlay and 34x34 launcher; got {}x{} and {}x{}.",gtk_widget_get_allocated_width(st.area),gtk_widget_get_allocated_height(st.area),gtk_widget_get_allocated_width(st.launcher),gtk_widget_get_allocated_height(st.launcher));st.failed=true;st.quitting=true;
            }
        } else if gtk_widget_get_allocated_width(st.area)!=expected_w || gtk_widget_get_allocated_height(st.area)!=expected_h || gtk_widget_get_mapped(st.area)==0 {
            st.failed=true;st.quitting=true;
        }
        let recheck=now.duration_since(st.input_check)>=Duration::from_millis(250);
        if st.ready&&recheck{
            if !passthrough(st.window){st.failed=true;st.quitting=true;}
            st.input_check=now;
        }
        let mut changed=false;
        loop { match st.rx.try_recv() {
            Ok(ev)=>{st.apply(ev,now);changed=true;}
            Err(mpsc::TryRecvError::Empty)=>break,
            Err(mpsc::TryRecvError::Disconnected)=>{st.quitting=true;break;}
        }}
        if st.quitting{st.voice.stop();g_main_loop_quit(st.main);return 0}
        if st.ready&&st.voice.tick(st.prefs.voice_input){changed=true;}
        if let Some(answer)=st.voice.answer.take(){sfx::emit(Cue::Drop,st.prefs.volume);st.open_reply(answer,5,now);changed=true;}
        if !st.reply.is_empty() && st.closing.is_none() && now>=st.close_at{st.closing=Some(now);changed=true;}
        if let Some(t)=st.closing{if now.duration_since(t).as_secs_f64()*st.prefs.ui_speed()>=CLOSE{st.reply.clear();st.closing=None;changed=true;}}
        if now>=st.act_until && !st.activity.is_empty() && st.width<=st.prefs.size() as f64+0.2{st.activity.clear();st.width_target=st.prefs.size() as f64;changed=true;}
        st.last=now;
        let speed=st.speed();
        let ui_speed=st.prefs.ui_speed();
        let target=if st.voice.listening&&motion::right(st){1.0_f64}else{0.};
        let side=st.mic_side;
        st.mic_side+=(target-side).clamp(-dt*ui_speed/0.24,dt*ui_speed/0.24);
        let level=st.mic_level;
        let goal=if st.voice.listening{st.voice.level}else{0.};
        st.mic_level+=(goal-level)*(1.-(-dt*16.).exp());
        if (st.mic_level-goal).abs()<0.009{st.mic_level=goal;}
        let mic_changed=side!=st.mic_side||level!=st.mic_level;
        let free=st.idle(now)&&!st.menu_open&&st.menu_progress<0.01;
        if !free && st.play.active(){st.play.cancel();changed=true;}
        if st.play.tick(now,free,speed){changed=true;}
        if !st.menu_open{
            st.drawer=None;
            if st.studio.open{st.menu_progress=0.;}
            st.studio.close();
        }
        if let Some(drawer)=st.drawer.as_mut(){
            if drawer.advance(dt*ui_speed/0.275){st.drawer=None;}
        }
        if now>=st.act_until {st.width_target=st.prefs.size() as f64;}
        let old=st.width;st.width=island::spring(st.width,&mut st.velocity,st.width_target,dt*ui_speed).max(st.prefs.size() as f64);
        let menu_old=st.menu_progress;
        let delta=dt*ui_speed/0.48;let target=if st.menu_open {1.0} else {0.0};
        st.menu_progress=if target>st.menu_progress{(st.menu_progress+delta).min(target)}else{(st.menu_progress-delta).max(target)};

        if let Some((_,_,Some(end)))=st.reaction{if now>=end{st.reaction=None;changed=true;}}
        if let Some((_,start,success))=st.celebration{if now.duration_since(start).as_secs_f64()*speed>=(if success{model::CELEBRATION_LEN}else{0.8}){st.celebration=None;st.next_blink=now+Duration::from_secs(3);changed=true;}}
        if let Some(start)=st.idle_blink{if now.duration_since(start).as_secs_f64()*speed>=0.23{st.idle_blink=None;changed=true;}}
        if let Some(mut preview)=st.preview{
            changed=true;
            let rate=if preview.kind==TestKind::Drop{ui_speed}else{speed};
            if preview.advance(now,st.menu_progress,rate){
                st.preview=None;st.menu_open=preview.reopen;st.next_blink=now+Duration::from_secs(3);
            }else{st.preview=Some(preview);}
        }
        if now>=st.next_blink && st.preview.is_none() && st.reaction.is_none() && st.celebration.is_none() && st.idle_blink.is_none(){
            st.idle_blink=Some(now);st.next_blink=now+Duration::from_millis(3300+st.seed%3200);changed=true;
            st.seed=st.seed.wrapping_mul(6364136223846793005).wrapping_add(1).max(1);
        }
        st.theme_enable.store(st.prefs.needs_wallpaper(),Ordering::Relaxed);
        while let Ok(rgb)=st.theme_rx.try_recv(){if st.prefs.wallpaper!=rgb{st.prefs.wallpaper=rgb;changed=true;}}
        let follow=st.prefs.follow_cursor&&free&&!st.play.active();
        st.gaze_enable.store(follow,Ordering::Relaxed);
        while let Ok((x,y))=st.gaze_rx.try_recv(){if follow{
            let (ix,iy,_,_)=st.positions(expected_w,expected_h);let sz=st.prefs.size() as f64;
            st.gaze_target=(((x-ix as f64-sz/2.)/850.).clamp(-1.,1.)*0.49,((y-iy as f64-sz/2.)/650.).clamp(-1.,1.)*0.34);
            st.gaze_last=now;
        }}
        if !follow||now.saturating_duration_since(st.gaze_last)>Duration::from_secs(2){st.gaze_target=(0.,0.);}
        let working=st.reaction.is_some()||now<st.act_until;
        if working{
            let (ix,iy,_,_)=st.positions(expected_w,expected_h);
            let r=st.prefs.size() as f64*0.5;
            let (dx,dy)=(st.cursor.0-ix as f64-r,st.cursor.1-iy as f64-r);
            let mag=dx.hypot(dy).max(85.);
            st.gaze_target=(0.49*dx/mag,0.34*dy/mag);
        }
        let old_gaze=st.gaze_pose;
        let rate=if working{17.}else{7.*speed};
        let mix=1.-(-dt*rate).exp();
        for (v,t) in [(&mut st.gaze_pose.0,st.gaze_target.0),(&mut st.gaze_pose.1,st.gaze_target.1)]{
            *v=if (*v-t).abs()<0.001{t}else{*v+(t-*v)*mix};
        }
        let compact=!st.studio.open && (menu_old>0. || st.menu_progress>0.);
        if !compact && (old_gaze!=st.gaze_pose || mic_changed){changed=true;}
        if st.ready&&!update_surfaces(st,now){
            eprintln!("Pixs: small surface geometry invalid; disconnecting.");
            hide(st.launcher);hide(st.menu_window);st.failed=true;st.quitting=true;
            g_main_loop_quit(st.main);return 0
        }

        if st.ack&&st.ready{
            // Both native controls are hidden before acknowledging remote input.
            if gtk_widget_get_visible(st.launcher)!=0||gtk_widget_get_visible(st.menu_window)!=0{
                st.failed=true;st.quitting=true;g_main_loop_quit(st.main);return 0
            }
            // Sync the unmap with the compositor before input injection.
            let display=gdk_display_get_default();
            if display.is_null(){st.failed=true;st.quitting=true;g_main_loop_quit(st.main);return 0}
            gdk_display_sync(display);
            st.ack=false;println!("INPUT_CLEAR");let _=io::stdout().flush();
        }
        let bubble_anim=!st.reply.is_empty() && (st.closing.is_some() || now.saturating_duration_since(st.opened).as_secs_f64()*ui_speed<=OPEN+0.03);
        let refresh=changed || (old-st.width).abs()>0.0 || bubble_anim || !st.ready
            || st.reaction.is_some() || st.celebration.is_some() || st.idle_blink.is_some();
        if refresh{
            gtk_widget_queue_draw(st.window);
        }else if compact {
            // Damage the union through the very last closing frame. Include
            // the microphone satellite and marker beyond the panel bounds.
            let (ix,iy,mx,my)=st.positions(expected_w,expected_h);
            let sz=st.prefs.size();
            let x=(ix.min(mx)-48).max(0);
            let y=(iy.min(my)-48).max(0);
            let x2=((ix+sz).max(mx+MENU_W)+48).min(expected_w);
            let y2=((iy+sz).max(my+MENU_H)+48).min(expected_h);
            gtk_widget_queue_draw_area(st.window,x,y,x2-x,y2-y);
        }else if st.studio.open{
            // GTK3 already tracks the previous window on drag; damage just the live avatar.
            let (x,y,w,_)=st.studio.view();
            let scale=w as f64/864.;
            gtk_widget_queue_draw_area(st.window,x+(18.*scale) as i32,y+(84.*scale) as i32,
                (324.*scale).ceil() as i32,(360.*scale).ceil() as i32);

        }
        1
    }
}
fn run()->Result<(),String>{
    let path=std::env::args_os().nth(1).ok_or("Usage: pixs-ui AVATAR.png")?;
    if !std::path::Path::new(&path).is_file(){return Err("Missing Pixs reference avatar".into())}
    let (tx,rx)=mpsc::channel();
    let mode=std::env::args_os().nth(2);
    let demo=mode.as_deref()==Some(std::ffi::OsStr::new("--demo"));
    let settings_demo=mode.as_deref()==Some(std::ffi::OsStr::new("--settings-demo"));
    thread::spawn(move||{
        if settings_demo { loop {thread::park();} }
        else if demo {
            thread::sleep(Duration::from_secs(2));
            for (kind,label) in [(Reaction::Screen,"Смотрю экран"),(Reaction::Move,"Двигаю курсор"),
                (Reaction::Click,"Нажимаю"),(Reaction::Type,"Печатаю"),(Reaction::Scroll,"Прокручиваю")] {
                if tx.send(Event::Activity(label.into(),3)).is_err()||tx.send(Event::React(kind)).is_err(){return}
                thread::sleep(Duration::from_millis(1000));
                if tx.send(Event::ReactEnd).is_err(){return}
                thread::sleep(Duration::from_millis(500));
            }
            let _=tx.send(Event::Done("Готово! Демонстрация завершена.".into(),5,true,false));
            thread::sleep(Duration::from_secs(9));
        }else{
            let stdin=io::stdin();for line in stdin.lock().lines(){match line{Ok(l) if l.len()<=2500=>{if let Some(e)=event(&l){if tx.send(e).is_err(){break}}},_=>break}}
        }
        let _=tx.send(Event::Quit);
    });
    unsafe{
        if gtk_init_check(ptr::null_mut(),ptr::null_mut())==0||gtk_layer_is_supported()==0{return Err("GTK3 Wayland layer-shell is unavailable".into())}
        let screen=gdk_screen_get_default();
        if screen.is_null(){return Err("No GDK screen".into())}
        let visual=gdk_screen_get_rgba_visual(screen);
        if visual.is_null(){return Err("No RGBA visual; refusing to cover your desktop".into())}
        let provider=gtk_css_provider_new();
        let css=cs("window#pixs-overlay, window#pixs-overlay.background, window#pixs-overlay:backdrop, window#pixs-overlay *, drawingarea#pixs-canvas { background: transparent; background-color: rgba(0,0,0,0); background-image: none; box-shadow: none; border-style: none; } window#pixs-overlay entry#pixs-chat-entry { color: #f5efff; caret-color: #f5efff; padding: 2px 6px; min-height: 24px; } window#pixs-overlay entry#pixs-chat-entry selection { background-color: #7354a4; color: white; }");
        gtk_css_provider_load_from_data(provider,css.as_ptr(),-1,ptr::null_mut());
        gtk_style_context_add_provider_for_screen(screen,provider,1000);g_object_unref(provider);
        let window=gtk_window_new(0);let area=gtk_drawing_area_new();
        gtk_widget_set_name(window,cs("pixs-overlay").as_ptr());
        gtk_widget_set_name(area,cs("pixs-canvas").as_ptr());
        gtk_window_set_title(window,cs("Pixs Desktop").as_ptr());gtk_window_set_decorated(window,0);
        gtk_window_set_accept_focus(window,0);gtk_window_set_focus_on_map(window,0);
        gtk_widget_set_can_focus(window,0);gtk_widget_set_can_focus(area,0);
        gtk_widget_set_visual(window,visual);gtk_widget_set_app_paintable(window,1);
        gtk_widget_set_app_paintable(area,1);
        gtk_layer_init_for_window(window);gtk_layer_set_namespace(window,cs("pixs-desktop").as_ptr());
        gtk_layer_set_layer(window,3);gtk_layer_set_keyboard_mode(window,0);gtk_layer_set_exclusive_zone(window,-1);
        for edge in 0..4{gtk_layer_set_anchor(window,edge,1);}
        let prefs=Prefs::load();let sz=prefs.size();
        let (launcher,launcher_box)=small_window(visual,sz,sz,"pixs-launcher",ptr::null_mut());
        let (w,h)=expected_size();let(x,y,mx,my)=settings::placement(prefs,w,h);
        gtk_layer_set_margin(launcher,1,w-x-sz);gtk_layer_set_margin(launcher,2,y);
        let chat=std::env::var("PIXS_CHAT_FD").ok().and_then(|v|v.parse::<i32>().ok()).filter(|v|*v>=3).map(|fd|{
            let entry=gtk_entry_new();gtk_widget_set_name(entry,cs("pixs-chat-entry").as_ptr());gtk_entry_set_width_chars(entry,14);
            gtk_entry_set_max_length(entry,600);gtk_entry_set_placeholder_text(entry,cs("Сообщение…").as_ptr());
            Chat{socket:UnixDatagram::from_raw_fd(fd),model:std::env::var("PIXS_CHAT_MODEL").unwrap_or_else(|_|"Локальная модель".into()),vision:std::env::var("PIXS_CHAT_VISION").as_deref()==Ok("1"),capture:false,page:true,busy:false,pending:None,entries:Vec::new(),selected:0,entry}
        });
        let (menu_window,menu_box)=small_window(visual,MENU_W,MENU_H,"pixs-settings",chat.as_ref().map(|ch|ch.entry).unwrap_or(ptr::null_mut()));
        gtk_layer_set_margin(menu_window,1,w-mx-MENU_W);gtk_layer_set_margin(menu_window,2,my);
        let(theme_enable,theme_rx)=theme::worker();
        let (gaze_enable,gaze_rx)=gaze::worker();
        let main=g_main_loop_new(ptr::null_mut(),0);let now=Instant::now();
        let state=Box::new(State{window,area,launcher,launcher_box,menu_window,menu_box,studio:studio::Studio::new(),main,rx,chat,voice:voice::Voice::new(),mic_side:0.,mic_level:0.,prev_frame:None,started:now,last:now,pacer:pacing::Pacer::from_env(),input_check:now,ready:false,quitting:false,failed:false,activity:String::new(),act_until:now,width:sz as f64,width_target:sz as f64,reply:String::new(),opened:now,close_at:now,closing:None,cursor:((x-22).max(3) as f64,(y+sz+8).min(h-18) as f64),velocity:0.,drawer:None,controls:picker::Controls::default(),play:play::Play::default(),reaction:None,celebration:None,variant:0,seed:(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64).max(1),next_blink:now+Duration::from_secs(3),idle_blink:None,prefs,edit_anchor:None,geometry:Some((sz,x,y,mx,my)),theme_enable,theme_rx,menu_open:false,menu_progress:0.,ack:false,save_failed:false,preview:None,gaze_enable,gaze_rx,gaze_target:(0.,0.),gaze_pose:(0.,0.),gaze_last:now,surfaces_changed:now});
        let data=Box::into_raw(state) as P;
        if let Some(ch)=(&*(data as *mut State)).chat.as_ref(){
            g_signal_connect_data(ch.entry,cs("activate").as_ptr(),chat_activate as *const () as *const c_void,data,ptr::null_mut(),0);
        }
        // GTK3's callbacks take the borrowed Cairo context from the window draw.
        g_signal_connect_data(window,cs("realize").as_ptr(),mapped as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(window,cs("map").as_ptr(),mapped as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(window,cs("draw").as_ptr(),draw_gtk3 as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(launcher_box,cs("draw").as_ptr(),small_draw as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(menu_box,cs("draw").as_ptr(),small_draw as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(launcher_box,cs("button-press-event").as_ptr(),launcher_press as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(menu_box,cs("button-press-event").as_ptr(),menu_press as *const () as *const c_void,data,ptr::null_mut(),0);
        for target in [launcher_box,launcher]{
            gtk_widget_add_events(target,(1<<2)|(1<<5)|(1<<9));
            for (name,func) in [
                ("motion-notify-event",play::motion as *const () as *const c_void),
                ("button-release-event",play::release as *const () as *const c_void),
                ("grab-broken-event",play::broken as *const () as *const c_void)
            ]{g_signal_connect_data(target,cs(name).as_ptr(),func,data,ptr::null_mut(),0);}
        }
        for target in [menu_box,menu_window]{
            gtk_widget_add_events(target,(1<<2)|(1<<5)|(1<<9));
            for (name,func) in [
                ("motion-notify-event",studio::motion as *const () as *const c_void),
                ("button-release-event",studio::release as *const () as *const c_void),
                ("grab-broken-event",studio::broken as *const () as *const c_void)
            ]{g_signal_connect_data(target,cs(name).as_ptr(),func,data,ptr::null_mut(),0);}
        }
        // Fallback when GDK delivers a button event directly to the toplevel.
        g_signal_connect_data(launcher,cs("button-press-event").as_ptr(),launcher_press as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(menu_window,cs("button-press-event").as_ptr(),menu_press as *const () as *const c_void,data,ptr::null_mut(),0);
        gtk_container_add(window,area);
        gtk_widget_show_all(window);gtk_widget_show_all(launcher);
        g_unix_signal_add(10,Some(open_settings_signal),data); // SIGUSR1 on Artix x86_64
        gtk_widget_add_tick_callback(window,Some(on_frame),data,None);
        g_timeout_add(40,Some(watchdog),data);
        g_main_loop_run(main);
        gtk_widget_destroy(launcher);gtk_widget_destroy(menu_window);gtk_widget_destroy(window);
        let state=Box::from_raw(data as *mut State);g_main_loop_unref(main);
        if state.failed{return Err("Pixs surface lost or incompatible display geometry".into())}
    }
    Ok(())
}
fn main(){ if let Err(e)=run(){eprintln!("Pixs: {e}");std::process::exit(1)} }
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn chat_protocol(){assert!(matches!(event("CHAT_REPLY 6869"),Some(Event::Chat(_,s)) if s=="hi"));assert!(event("CHAT_PENDING zz").is_none());assert!(event("CHAT_REPLY 41 extra").is_none());assert_eq!(hex("hi"),"6869");}
    #[test]fn events(){assert!(matches!(event("MOVE 1 2"),Some(Event::Move(_, _))));assert!(event("MOVE -1 0").is_none());assert!(event("REPLY 5 d09f").is_some());assert!(event("REPLY 0 41").is_none());assert!(event("ACT 5 zz").is_none());assert!(event("EXEC 5 41").is_none());assert!(matches!(event("REACT click"),Some(Event::React(Reaction::Click))));assert!(matches!(event("DONE 5 41"),Some(Event::Done(_,5,true,true))));assert!(matches!(event("FAIL 5 41"),Some(Event::Done(_,5,false,true))));assert!(matches!(event("FINISH 5 41"),Some(Event::Done(_,5,true,false))));assert!(event("REACT exec").is_none());assert!(event("REACT drag").is_some());assert!(event("TEST drop").is_some());assert!(matches!(event("END"),Some(Event::ReactEnd)));}
    #[test]fn preview_sequence(){
        let start=Instant::now();let kind=TestKind::Action(Reaction::Click);
        let mut p=Preview{kind,started:None,reopen:true,variant:0};
        assert!(!p.advance(start,0.75,0.65));assert!(p.started.is_none());
        assert!(!p.advance(start,0.,0.65));assert!(p.started.is_some());
        assert!(!p.advance(start+Duration::from_millis(100),0.,0.65));
        assert!(p.advance(start+Duration::from_secs(3),0.,0.65));assert!(p.reopen);
        for(name,_) in settings::TESTS{assert!(TestKind::parse(name).is_some());}
        assert!(matches!(event("TEST click"),Some(Event::Test(TestKind::Action(Reaction::Click)))));
        assert!(event("TEST exec").is_none());assert!(event("TEST click 10 20").is_none());
    }
    #[test]fn animation(){assert_eq!(ease(0.),0.);assert_eq!(ease(1.),1.);assert!(island::spring(34.,&mut 0.,200.,0.1)>34.);}
}
