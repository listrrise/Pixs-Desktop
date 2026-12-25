//! Pixs native GTK3/Wayland layer-shell renderer, no Cargo dependencies.
//! The existing restricted desktop bridge supplies bounded line messages over stdin.
use std::{ffi::{c_char,c_int,c_uint,c_void,CString}, io::{self,BufRead,Write}, ptr,
          sync::mpsc::{self,Receiver}, thread, time::{Duration,Instant}};
mod model;
mod settings;
mod gaze;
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
const OPEN: f64 = 0.42;
const CLOSE: f64 = 0.52;
const BG: [f64;4] = [0.105,0.087,0.14,0.97];
const PURPLE: [f64;4] = [0.71,0.47,1.0,1.0];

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
    fn gtk_window_set_resizable(w:P,b:B);
    fn gtk_window_set_title(w:P,t:*const c_char);
    fn gtk_window_set_decorated(w:P,decorated:B);
    fn gtk_window_set_accept_focus(w:P,b:B);
    fn gtk_window_set_focus_on_map(w:P,b:B);
    fn gtk_container_add(w:P,child:P);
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
    fn gtk_widget_get_window(w:P)->P;
    fn gtk_widget_get_screen(w:P)->P;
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
    fn cairo_stroke(c:P); fn cairo_set_line_width(c:P,w:f64);
    fn cairo_save(c:P); fn cairo_restore(c:P); fn cairo_clip(c:P);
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
fn ease(t:f64)->f64 {settings::smooth(t)}
fn approach(cur:f64,target:f64,dt:f64)->f64 {
    let v=target+(cur-target)*(-dt*13.0).exp(); if (v-target).abs()<0.15 {target} else {v}
}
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
enum TestKind{Action(Reaction),Success,Error}
impl TestKind{
    fn parse(name:&str)->Option<Self>{match name{
        "success"=>Some(Self::Success),"error"=>Some(Self::Error),
        other=>Reaction::parse(other).map(Self::Action),
    }}
    fn duration(self)->f64{match self{Self::Action(r)=>r.duration(),Self::Success=>model::CELEBRATION_LEN,Self::Error=>0.8}}
    fn apply(self,p:&mut Pose,t:f64,variant:u8){match self{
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
enum Event {Move(f64,f64), Activity(String,u64), Reply(String,u64), React(Reaction), ReactEnd, Done(String,u64,bool,bool), Test(TestKind), Clear, Quit}
fn event(line:&str)->Option<Event>{
    let mut p=line.split_whitespace();
    match p.next()?{
        "MOVE"=>{let x=p.next()?.parse::<i32>().ok()?;let y=p.next()?.parse::<i32>().ok()?;
            if !(0..W).contains(&x)||!(0..H).contains(&y)||p.next().is_some(){None}else{Some(Event::Move(x as f64,y as f64))}},
        "ACT"|"REPLY"|"DONE"|"FAIL"|"FINISH"=>{let op=line.split_whitespace().next()?;let n=p.next()?.parse::<u64>().ok()?;let s=decode_hex(p.next()?)?;
            if n==0||n>120||s.is_empty()||p.next().is_some(){return None}
            match op {"ACT"=>Some(Event::Activity(s,n)),"DONE"=>Some(Event::Done(s,n,true,true)),"FAIL"=>Some(Event::Done(s,n,false,true)),"FINISH"=>Some(Event::Done(s,n,true,false)),_=>Some(Event::Reply(s,n))}},
        "REACT"=>{let r=Reaction::parse(p.next()?)?;if p.next().is_some(){None}else{Some(Event::React(r))}},
        "END"=>if p.next().is_none(){Some(Event::ReactEnd)}else{None},
        "TEST"=>{let kind=TestKind::parse(p.next()?)?;if p.next().is_some(){None}else{Some(Event::Test(kind))}},
        "CLEAR"=>Some(Event::Clear),"QUIT"=>Some(Event::Quit),_=>None
    }
}
struct State {
    window:P, area:P, launcher:P, menu_window:P, main:P, rx:Receiver<Event>,
    started:Instant, last:Instant, input_check:Instant, ready:bool, quitting:bool, failed:bool,
    activity:String, act_until:Instant, width:f64, width_target:f64,
    reply:String, opened:Instant, close_at:Instant, closing:Option<Instant>,
    cursor:Option<(f64,f64)>, cursor_until:Instant,
    reaction:Option<(Reaction,Instant,Option<Instant>)>, celebration:Option<(u8,Instant,bool)>,
    variant:u8, seed:u64, next_blink:Instant, idle_blink:Option<Instant>,
    prefs:Prefs, menu_open:bool, menu_progress:f64, ack:bool, save_failed:bool, preview:Option<Preview>,
    gaze_enable:Arc<AtomicBool>, gaze_rx:Receiver<gaze::Point>, gaze_target:(f64,f64), gaze_pose:(f64,f64), gaze_last:Instant, surfaces_changed:Instant,
}
impl State {
    fn speed(&self)->f64{self.prefs.speed()}
    fn idle(&self,now:Instant)->bool{self.preview.is_none() && now>=self.act_until && self.reaction.is_none() && self.celebration.is_none() && self.reply.is_empty()}
    fn begin_preview(&mut self,kind:TestKind,now:Instant)->bool{
        if !self.ready||!self.idle(now){return false}
        let reopen=self.menu_open||self.menu_progress>0.5;
        let variant=if kind==TestKind::Success{
            self.variant=model::random_next(&mut self.seed,self.variant);self.variant
        }else{self.variant};
        self.preview=Some(Preview{kind,started:None,reopen,variant});
        self.menu_open=false;self.idle_blink=None;
        true
    }
    fn open_reply(&mut self,msg:String,n:u64,now:Instant){
        self.reply=msg;self.opened=now;self.close_at=now+Duration::from_secs(n)+Duration::from_secs_f64(OPEN/self.speed());self.closing=None;
        self.menu_open=false;
    }
    fn save_prefs(&mut self){
        self.save_failed=if let Err(e)=self.prefs.save(){eprintln!("Pixs: settings not saved: {e}");true}else{false};
    }
    fn apply(&mut self, ev:Event, now:Instant){
        match ev {
            Event::Move(x,y)=>{self.cursor=Some((x,y));self.cursor_until=now+Duration::from_secs(8);}
            Event::Activity(msg,n)=>{self.preview=None;self.activity=msg;self.act_until=now+Duration::from_secs(n);self.menu_open=false;}
            Event::Reply(msg,n)=>{self.preview=None;self.open_reply(msg,n,now);self.act_until=now;}
            Event::React(kind)=>{self.preview=None;self.reaction=Some((kind,now,None));self.celebration=None;self.idle_blink=None;self.menu_open=false;self.ack=true;}
            Event::ReactEnd=>{if let Some((kind,start,_))=self.reaction{let d=kind.duration()/self.speed();let elapsed=now.saturating_duration_since(start).as_secs_f64();let finish=(elapsed/d).ceil().max(1.)*d;self.reaction=Some((kind,start,Some(start+Duration::from_secs_f64(finish))));}}
            Event::Done(msg,n,success,automatic)=>{
                self.preview=None;
                if !automatic||self.prefs.auto_notify{self.open_reply(msg,n,now);}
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
        p.yaw+=self.gaze_pose.0;p.pitch+=self.gaze_pose.1;
        let menu=settings::smooth(self.menu_progress);
        p.yaw=p.yaw*(1.-menu)+0.58*menu;p.pitch=p.pitch*(1.-menu)-0.055*menu;p.roll*=1.-menu;
        p
    }
    fn bubble(&self, now:Instant)->f64{
        if self.reply.is_empty(){return 0.0}
        if let Some(t)=self.closing {return 1.0-ease(now.saturating_duration_since(t).as_secs_f64()*self.speed()/CLOSE)}
        ease(now.saturating_duration_since(self.opened).as_secs_f64()*self.speed()/OPEN)
    }
}
unsafe fn color(c:P,v:[f64;4]){cairo_set_source_rgba(c,v[0],v[1],v[2],v[3])}
unsafe fn rounded(c:P,x:f64,y:f64,w:f64,h:f64,r:f64){
    let r=r.min(w/2.0).min(h/2.0).max(0.0); let a=std::f64::consts::PI;
    cairo_new_sub_path(c);cairo_arc(c,x+w-r,y+r,r,-a/2.0,0.0);cairo_arc(c,x+w-r,y+h-r,r,0.0,a/2.0);
    cairo_arc(c,x+r,y+h-r,r,a/2.0,a);cairo_arc(c,x+r,y+r,r,a,1.5*a);cairo_close_path(c);
}
unsafe fn panel(c:P,x:f64,y:f64,w:f64,h:f64,r:f64){
    rounded(c,x,y+2.0,w,h,r);color(c,[0.,0.,0.,0.22]);cairo_fill(c);
    rounded(c,x,y,w,h,r);color(c,BG);cairo_fill_preserve(c);
    color(c,[0.65,0.42,0.98,0.30]);cairo_set_line_width(c,0.8);cairo_stroke(c);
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
unsafe fn toggle(c:P,x:f64,y:f64,on:bool,a:f64){
    rounded(c,x,y,36.,20.,10.);
    color(c,if on{[0.62,0.34,0.98,a]}else{[0.26,0.24,0.32,a]});cairo_fill(c);
    dot(c,x+(if on{26.}else{10.}),y+10.,7.1,[0.97,0.95,1.,a]);
}
unsafe fn menu(c:P,st:&State,right:f64,top:f64,now:Instant){
    let e=settings::smooth(st.menu_progress);
    let (width,height)=settings::dimensions(st.menu_progress);
    let x=right-width;let radius=17.+4.*e;
    panel(c,x,top,width,height,radius);
    // Keep controls inside the growing rounded surface.
    cairo_save(c);rounded(c,x,top,width,height,radius);cairo_clip(c);
    let left=right-MENU_W as f64;
    let a=settings::smooth(((e-0.58)/0.42).clamp(0.,1.));
    if a>0.001{
        rounded(c,left+13.,top+13.,94.,394.,14.);color(c,[0.18,0.13,0.25,0.55*a]);cairo_fill(c);
        label(c,"Настройки",15.,left+123.,top+14.,a);
        let x1=left+317.;let y1=top+22.;color(c,[0.78,0.74,0.85,a]);cairo_set_line_width(c,1.8);
        cairo_move_to(c,x1-4.,y1-4.);cairo_line_to(c,x1+4.,y1+4.);
        cairo_move_to(c,x1+4.,y1-4.);cairo_line_to(c,x1-4.,y1+4.);cairo_stroke(c);
        label(c,"Наушники",13.,left+123.,top+49.,a);
        toggle(c,left+288.,top+46.,st.prefs.headphones,a);
        label(c,"Автоуведомления",13.,left+123.,top+81.,a);
        toggle(c,left+288.,top+78.,st.prefs.auto_notify,a);
        let portal=std::env::var("PIXS_BACKEND").as_deref()==Ok("portal");
        label(c,if portal{"Взгляд: Hyprland"}else{"Взгляд за курсором"},13.,left+123.,top+113.,if portal{a*0.55}else{a});
        toggle(c,left+288.,top+110.,st.prefs.follow_cursor&&!portal,if portal{a*0.55}else{a});
        label(c,"Скорость",12.,left+123.,top+144.,0.87*a);
        label(c,settings::SPEED_LABELS[st.prefs.speed_index],12.,left+288.,top+144.,a);
        let track_x=left+132.;let track_y=top+178.;
        rounded(c,track_x,track_y-2.,180.,4.,2.);color(c,[0.33,0.28,0.43,a]);cairo_fill(c);
        if st.prefs.speed_index>0{rounded(c,track_x,track_y-2.,45.*st.prefs.speed_index as f64,4.,2.);color(c,[0.62,0.34,0.98,a]);cairo_fill(c);}
        for i in 0..5 {dot(c,track_x+45.*i as f64,track_y,if i==st.prefs.speed_index{6.5}else{3.},if i==st.prefs.speed_index{[0.85,0.69,1.,a]}else{[0.55,0.48,0.67,a]});}
        label(c,"Тест анимации",12.,left+123.,top+203.,0.87*a);
        for (i,(_,name)) in settings::TESTS.iter().enumerate(){
            let bx=left+settings::TEST_X+(i%3) as f64*settings::TEST_STEP_X;
            let by=top+settings::TEST_Y+(i/3) as f64*settings::TEST_STEP_Y;
            rounded(c,bx,by,settings::TEST_W,settings::TEST_H,7.);color(c,[0.25,0.19,0.36,0.93*a]);cairo_fill(c);
            let l=layout(c,name,11.,None,None);let(w,h)=measure(l);
            show(c,l,bx+(settings::TEST_W-w as f64)*0.5,by+(settings::TEST_H-h as f64)*0.5,a);g_object_unref(l);
        }
        for (i,(name,value)) in [
            ("Форма",["Ромб","Сфера","Куб"][st.prefs.shape]),
            ("Цвет",["Фиолетовый","Голубой","Розовый","Мятный","Янтарный"][st.prefs.palette]),
            ("Аксессуар",["Нет","Ушки","Антенна"][st.prefs.accessory])
        ].iter().enumerate(){
            let y=top+324.+28.*i as f64;
            rounded(c,left+123.,y,200.,25.,8.);color(c,[0.25,0.19,0.36,0.93*a]);cairo_fill(c);
            label(c,name,11.,left+131.,y+5.,a);label(c,value,11.,left+223.,y+5.,a);
        }
        if st.save_failed{label(c,"Не сохранено",10.,left+22.,top+373.,a);}
    }
    let cx=(right-17.)*(1.-e)+(left+60.)*e;
    let cy=top+18.+(198.-18.)*e;
    model::draw(c,cx,cy,10.9+23.0*e,st.pose(now),st.prefs);
    cairo_restore(c);
}
extern "C" fn draw(_:P,c:P,w:c_int,h:c_int,data:P){
    unsafe{
        let st=&mut *(data as *mut State);let now=Instant::now();
        // GTK3 app-paintable ARGB surface: preserve explicitly transparent pixels.
        cairo_set_operator(c,1); // SOURCE
        color(c,[0.,0.,0.,0.]); cairo_paint(c);
        cairo_set_operator(c,2); // OVER
        let live=now<st.act_until && !st.activity.is_empty();
        let status=layout(c,&st.activity,12.0,None,None);
        let (sw,sh)=measure(status);st.width_target=if live{(sw as f64+47.0).clamp(34.0,300.0)}else{34.0};
        let right=w as f64-MARGIN_RIGHT as f64;let top=MARGIN_TOP as f64;let x=right-st.width;
        let v=st.bubble(now);
        // Organic neck: the droplet stretches out, narrows at its waist, then separates.
        if v>0.001 && st.menu_progress<0.02 {
            let body=layout(c,&st.reply,13.0,Some(244),Some(300));
            let (bw,bh)=measure(body);let width=(bw as f64+28.0).clamp(100.0,272.0);
            let height=(bh as f64+28.0).max(42.0);
            let scale=0.16+0.84*v;let cx=right-17.0;let by=top+17.0+v*34.0;
            let right_b=cx+(right-cx)*v;let bx=right_b-width*scale;
            let neck=(4.0*v*(1.0-v)).max(0.0).sqrt();
            if neck>0.01{
                let waist=6.0+6.0*neck;let end=by+10.0*scale;
                cairo_new_path(c);cairo_move_to(c,cx-13.0,top+24.0);
                cairo_curve_to(c,cx-waist,top+40.0,cx-2.0*neck,end-10.0,cx-16.0*scale,end);
                cairo_line_to(c,cx+16.0*scale,end);
                cairo_curve_to(c,cx+2.0*neck,end-10.0,cx+waist,top+40.0,cx+13.0,top+24.0);
                cairo_close_path(c);color(c,BG);cairo_fill(c);
            }
            cairo_save(c);cairo_translate(c,bx,by);cairo_scale(c,scale,scale);
            panel(c,0.0,0.0,width,height,16.0);
            show(c,body,14.0,12.0,((v-0.42)/0.58).clamp(0.0,1.0));
            cairo_restore(c);g_object_unref(body);
        }
        // Real small windows own the idle pill and the opened controls.
        // On transition/while active, paint them on the pass-through canvas.
        let small_visible=st.idle(now) && (gtk_widget_get_mapped(st.launcher)!=0||gtk_widget_get_mapped(st.menu_window)!=0);
        if !small_visible{
        if st.menu_progress>0.001{menu(c,st,right,top,now);}else{
        panel(c,x,top,st.width,34.0,17.0);
        // Avatar stays visible in the right-hand corner while the pill expands leftward.
        model::draw(c,right-17.0,top+18.0,10.9,st.pose(now),st.prefs);
        if st.width>45.0{
            cairo_save(c);rounded(c,x+7.0,top+2.0,(st.width-42.0).max(1.0),30.0,5.0);cairo_clip(c);
            show(c,status,x+12.0,top+(34.0-sh as f64)/2.0,((st.width-42.0)/30.0).clamp(0.0,1.0));cairo_restore(c);
        }
        }
        }
        g_object_unref(status);
        if let Some((px,py))=st.cursor{
            if now<st.cursor_until{
                cairo_save(c);cairo_translate(c,px*w as f64/W as f64,py*h as f64/H as f64);cairo_new_path(c);
                cairo_move_to(c,0.0,0.0);cairo_line_to(c,0.0,23.0);cairo_line_to(c,7.0,17.0);
                cairo_line_to(c,12.0,27.0);cairo_line_to(c,17.0,24.0);cairo_line_to(c,12.0,14.0);
                cairo_line_to(c,22.0,14.0);cairo_close_path(c);color(c,PURPLE);cairo_fill_preserve(c);
                color(c,[0.12,0.06,0.20,1.]);cairo_set_line_width(c,1.5);cairo_stroke(c);cairo_restore(c);
            }
        }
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
// The full-screen drawing surface stays permanently pass-through. The visible
// launcher and settings panel are independent, ordinary fixed-size layer
// windows, with default input regions and a real GtkEventBox child. They never
// call GDK pass-through or shape APIs: those caused unreliable click targets.
unsafe fn hide(w:P){if gtk_widget_get_visible(w)!=0{gtk_widget_hide(w);}}
unsafe fn update_surfaces(st:&mut State,now:Instant)->bool{
    let idle=st.idle(now);
    let launcher=idle&&!st.menu_open&&st.menu_progress<=0.001&&st.width<=34.15;
    let expanded=idle&&st.menu_open&&st.menu_progress>=0.999;
    if !launcher{hide(st.launcher);}
    if !expanded{hide(st.menu_window);}
    if launcher&&gtk_widget_get_visible(st.launcher)==0{gtk_widget_show_all(st.launcher);st.surfaces_changed=now;}
    if expanded&&gtk_widget_get_visible(st.menu_window)==0{gtk_widget_show_all(st.menu_window);st.surfaces_changed=now;}
    // No interactive surface is ever as large as the desktop.
    for (win,w,h) in [(st.launcher,34,34),(st.menu_window,MENU_W,MENU_H)]{
        if gtk_widget_get_mapped(win)!=0 {
            let aw=gtk_widget_get_allocated_width(win);let ah=gtk_widget_get_allocated_height(win);
            if aw>w||ah>h||((aw!=w||ah!=h)&&now.saturating_duration_since(st.surfaces_changed)>Duration::from_secs(1)){
                hide(win);return false
            }
        }
    }
    true
}
extern "C" fn small_draw(widget:P,c:P,data:P)->B{unsafe{
    let st=&*(data as *mut State);let now=Instant::now();
    cairo_set_operator(c,1);color(c,[0.,0.,0.,0.]);cairo_paint(c);cairo_set_operator(c,2);
    if gtk_widget_get_allocated_width(widget)==34{
        panel(c,0.,0.,34.,34.,17.);
        model::draw(c,17.,18.,10.9,st.pose(now),st.prefs);
    }else{
        menu(c,st,MENU_W as f64,0.,now);
    }
}1}
extern "C" fn small_mapped(_:P,canvas:P){unsafe{gtk_widget_queue_draw(canvas);}}
// SIGUSR1 is a local-only convenience to open settings if the compositor
// rejects pointer input. It never grants any additional remote operations.
extern "C" fn open_settings_signal(data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    if st.ready&&st.idle(Instant::now()){
        st.menu_open=!st.menu_open;hide(st.launcher);hide(st.menu_window);gtk_widget_queue_draw(st.window);
    }
}1}
extern "C" fn launcher_press(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);let mut button=0;
    if !st.ready||!st.idle(Instant::now())||gdk_event_get_button(event,&mut button)==0||button!=1{return 0}
    st.menu_open=true;hide(st.launcher);gtk_widget_queue_draw(st.window);
}1}
extern "C" fn menu_press(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    if !st.ready||!st.idle(Instant::now()){return 0}
    let(mut x,mut y,mut button)=(0.,0.,0);
    if gdk_event_get_button(event,&mut button)==0||button!=1||gdk_event_get_coords(event,&mut x,&mut y)==0{return 0}
    match settings::hit(x,y,1.,true){
        Hit::Close=>{st.menu_open=false;hide(st.menu_window);}
        Hit::Headphones=>{st.prefs.headphones=!st.prefs.headphones;st.save_prefs();}
        Hit::Notify=>{st.prefs.auto_notify=!st.prefs.auto_notify;st.save_prefs();}
        Hit::Follow=>{if std::env::var("PIXS_BACKEND").as_deref()!=Ok("portal"){st.prefs.follow_cursor=!st.prefs.follow_cursor;st.save_prefs();}}
        Hit::Shape=>{st.prefs.shape=(st.prefs.shape+1)%3;st.save_prefs();}
        Hit::Palette=>{st.prefs.palette=(st.prefs.palette+1)%5;st.save_prefs();}
        Hit::Accessory=>{st.prefs.accessory=(st.prefs.accessory+1)%3;st.save_prefs();}
        Hit::Speed(n)=>{st.prefs.speed_index=n;st.save_prefs();}
        Hit::Test(i)=>{if let Some(kind)=settings::TESTS.get(i).and_then(|(name,_)|TestKind::parse(name)){
            if st.begin_preview(kind,Instant::now()){hide(st.menu_window);hide(st.launcher);}
        }}
        _=>return 1,
    }
    gtk_widget_queue_draw(st.window);gtk_widget_queue_draw(st.menu_window);
}1}
unsafe fn small_window(visual:P,w:i32,h:i32,name:&str)->(P,P){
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
    gtk_event_box_set_visible_window(eventbox,1);gtk_event_box_set_above_child(eventbox,1);
    gtk_widget_add_events(eventbox,1<<8);gtk_widget_add_events(window,1<<8);
    gtk_container_add(eventbox,child);gtk_container_add(window,eventbox);
    (window,eventbox)
}
extern "C" fn mapped(widget:P,_data:P){unsafe{passthrough(widget);}}
extern "C" fn draw_gtk3(widget:P,c:P,data:P)->B{
    unsafe{draw(widget,c,gtk_widget_get_allocated_width(widget),gtk_widget_get_allocated_height(widget),data);}
    1
}
extern "C" fn tick(data:P)->B{
    unsafe{
        let st=&mut *(data as *mut State);let now=Instant::now();
        let (expected_w,expected_h)=expected_size();
        if !st.ready {
            if gtk_widget_get_mapped(st.area)!=0 && gtk_widget_get_allocated_width(st.area)==expected_w
                && gtk_widget_get_allocated_height(st.area)==expected_h && passthrough(st.window)
                && gtk_widget_get_mapped(st.launcher)!=0
                && gtk_widget_get_allocated_width(st.launcher)==34 && gtk_widget_get_allocated_height(st.launcher)==34{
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
        if st.quitting{g_main_loop_quit(st.main);return 0}
        if !st.reply.is_empty() && st.closing.is_none() && now>=st.close_at{st.closing=Some(now);changed=true;}
        if let Some(t)=st.closing{if now.duration_since(t).as_secs_f64()*st.speed()>=CLOSE{st.reply.clear();st.closing=None;changed=true;}}
        if st.cursor.is_some() && now>=st.cursor_until{st.cursor=None;changed=true}
        if now>=st.act_until && !st.activity.is_empty(){st.activity.clear();st.width_target=34.0;changed=true;}
        let dt=now.duration_since(st.last).as_secs_f64().min(0.1);st.last=now;
        let speed=st.speed();
        let old=st.width;st.width=approach(st.width,st.width_target,dt*speed);
        let menu_old=st.menu_progress;
        let delta=dt*speed/0.56;let target=if st.menu_open {1.0} else {0.0};
        st.menu_progress=if target>st.menu_progress{(st.menu_progress+delta).min(target)}else{(st.menu_progress-delta).max(target)};
        if (st.menu_progress-menu_old).abs()>1e-8{changed=true;}
        if let Some((_,_,Some(end)))=st.reaction{if now>=end{st.reaction=None;changed=true;}}
        if let Some((_,start,success))=st.celebration{if now.duration_since(start).as_secs_f64()*speed>=(if success{model::CELEBRATION_LEN}else{0.8}){st.celebration=None;st.next_blink=now+Duration::from_secs(3);changed=true;}}
        if let Some(start)=st.idle_blink{if now.duration_since(start).as_secs_f64()*speed>=0.23{st.idle_blink=None;changed=true;}}
        if let Some(mut preview)=st.preview{
            changed=true;
            if preview.advance(now,st.menu_progress,speed){
                st.preview=None;st.menu_open=preview.reopen;st.next_blink=now+Duration::from_secs(3);
            }else{st.preview=Some(preview);}
        }
        if now>=st.next_blink && st.preview.is_none() && st.reaction.is_none() && st.celebration.is_none() && st.idle_blink.is_none(){
            st.idle_blink=Some(now);st.next_blink=now+Duration::from_millis(3300+st.seed%3200);changed=true;
            st.seed=st.seed.wrapping_mul(6364136223846793005).wrapping_add(1).max(1);
        }
        let follow=st.prefs.follow_cursor&&st.idle(now)&&!st.menu_open&&st.menu_progress<0.01;
        st.gaze_enable.store(follow,Ordering::Relaxed);
        while let Ok((x,y))=st.gaze_rx.try_recv(){if follow{
            st.gaze_target=(((x-(W as f64-MARGIN_RIGHT as f64-17.))/850.).clamp(-1.,1.)*0.49,
                ((y-(MARGIN_TOP as f64+18.))/650.).clamp(-1.,1.)*0.34);
            st.gaze_last=now;
        }}
        if !follow||now.saturating_duration_since(st.gaze_last)>Duration::from_secs(2){st.gaze_target=(0.,0.);}
        let old_gaze=st.gaze_pose;
        let mix=1.-(-dt*7.*speed).exp();
        for (v,t) in [(&mut st.gaze_pose.0,st.gaze_target.0),(&mut st.gaze_pose.1,st.gaze_target.1)]{
            *v=if (*v-t).abs()<0.001{t}else{*v+(t-*v)*mix};
        }
        if old_gaze!=st.gaze_pose {changed=true;}
        let old_surfaces=(gtk_widget_get_visible(st.launcher),gtk_widget_get_visible(st.menu_window));
        if st.ready&&!update_surfaces(st,now){
            eprintln!("Pixs: small surface geometry invalid; disconnecting.");
            hide(st.launcher);hide(st.menu_window);st.failed=true;st.quitting=true;
            g_main_loop_quit(st.main);return 0
        }
        if old_surfaces!=(gtk_widget_get_visible(st.launcher),gtk_widget_get_visible(st.menu_window)){changed=true;}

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
        let bubble_anim=!st.reply.is_empty() && (st.closing.is_some() || now.duration_since(st.opened).as_secs_f64()*speed<=OPEN+0.03);
        if changed || (old-st.width).abs()>0.0 || bubble_anim || !st.ready
            || st.reaction.is_some() || st.celebration.is_some() || st.idle_blink.is_some(){
            gtk_widget_queue_draw(st.window);
            if gtk_widget_get_visible(st.launcher)!=0{gtk_widget_queue_draw(st.launcher);}
            if gtk_widget_get_visible(st.menu_window)!=0{gtk_widget_queue_draw(st.menu_window);}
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
            thread::sleep(Duration::from_secs(7));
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
        let css=cs("window#pixs-overlay, window#pixs-overlay.background, window#pixs-overlay:backdrop, window#pixs-overlay *, drawingarea#pixs-canvas { background: transparent; background-color: rgba(0,0,0,0); background-image: none; box-shadow: none; border-style: none; }");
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
        let (launcher,launcher_box)=small_window(visual,34,34,"pixs-launcher");
        let (menu_window,menu_box)=small_window(visual,MENU_W,MENU_H,"pixs-settings");
        let (gaze_enable,gaze_rx)=gaze::worker();
        let main=g_main_loop_new(ptr::null_mut(),0);let now=Instant::now();
        let state=Box::new(State{window,area,launcher,menu_window,main,rx,started:now,last:now,input_check:now,ready:false,quitting:false,failed:false,activity:String::new(),act_until:now,width:34.0,width_target:34.0,reply:String::new(),opened:now,close_at:now,closing:None,cursor:None,cursor_until:now,reaction:None,celebration:None,variant:0,seed:(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64).max(1),next_blink:now+Duration::from_secs(3),idle_blink:None,prefs:Prefs::load(),menu_open:false,menu_progress:0.,ack:false,save_failed:false,preview:None,gaze_enable,gaze_rx,gaze_target:(0.,0.),gaze_pose:(0.,0.),gaze_last:now,surfaces_changed:now});
        let data=Box::into_raw(state) as P;
        // GTK3's callbacks take the borrowed Cairo context from the window draw.
        g_signal_connect_data(window,cs("realize").as_ptr(),mapped as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(window,cs("map").as_ptr(),mapped as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(window,cs("draw").as_ptr(),draw_gtk3 as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(launcher,cs("map").as_ptr(),small_mapped as *const () as *const c_void,window,ptr::null_mut(),0);
        g_signal_connect_data(menu_window,cs("map").as_ptr(),small_mapped as *const () as *const c_void,window,ptr::null_mut(),0);
        g_signal_connect_data(launcher_box,cs("draw").as_ptr(),small_draw as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(menu_box,cs("draw").as_ptr(),small_draw as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(launcher_box,cs("button-press-event").as_ptr(),launcher_press as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(menu_box,cs("button-press-event").as_ptr(),menu_press as *const () as *const c_void,data,ptr::null_mut(),0);
        // Fallback when GDK delivers a button event directly to the toplevel.
        g_signal_connect_data(launcher,cs("button-press-event").as_ptr(),launcher_press as *const () as *const c_void,data,ptr::null_mut(),0);
        g_signal_connect_data(menu_window,cs("button-press-event").as_ptr(),menu_press as *const () as *const c_void,data,ptr::null_mut(),0);
        gtk_container_add(window,area);
        gtk_widget_show_all(window);gtk_widget_show_all(launcher);
        g_unix_signal_add(10,Some(open_settings_signal),data); // SIGUSR1 on Artix x86_64
        g_timeout_add(16,Some(tick),data);g_main_loop_run(main);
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
    #[test]fn events(){assert!(matches!(event("MOVE 1 2"),Some(Event::Move(_, _))));assert!(event("MOVE -1 0").is_none());assert!(event("REPLY 5 d09f").is_some());assert!(event("REPLY 0 41").is_none());assert!(event("ACT 5 zz").is_none());assert!(event("EXEC 5 41").is_none());assert!(matches!(event("REACT click"),Some(Event::React(Reaction::Click))));assert!(matches!(event("DONE 5 41"),Some(Event::Done(_,5,true,true))));assert!(matches!(event("FAIL 5 41"),Some(Event::Done(_,5,false,true))));assert!(matches!(event("FINISH 5 41"),Some(Event::Done(_,5,true,false))));assert!(event("REACT exec").is_none());assert!(matches!(event("END"),Some(Event::ReactEnd)));}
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
    #[test]fn animation(){assert_eq!(ease(0.),0.);assert_eq!(ease(1.),1.);assert!(approach(34.,200.,0.1)>34.);}
}
