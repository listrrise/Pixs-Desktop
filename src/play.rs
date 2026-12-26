//! Only the launcher owns the pointer grab. All extra drawing uses the
//! existing pass-through layer, including the off-widget parts of the spring.
use super::*;
use std::f64::consts::{PI,TAU};
pub(super) const LEN:f64=2.16;
type Point=(f64,f64);
#[derive(Default)]
pub(super) struct Play {
    hold:Option<(Instant,Point)>,
    offset:Point,
    released:Option<Instant>,
    glance:Option<Instant>,
    due:Option<Instant>,
}
impl Play{
    pub fn held(&self)->bool{self.hold.is_some()}
    pub fn active(&self)->bool{self.held()||self.released.is_some()}
    pub fn start(&mut self,point:Point,now:Instant){
        self.hold=Some((now,point));self.released=None;self.offset=(0.,0.);self.glance=None;
    }
    fn motion(&mut self,x:f64,y:f64){
        if let Some((_,(x0,y0)))=self.hold{
            let (dx,dy)=(x-x0,y-y0);let r=dx.hypot(dy);
            if !r.is_finite(){return}
            self.offset=if r<4.{(0.,0.)}else{
                let k=165.*(r/165.).tanh()/r;(dx*k,dy*k)
            };
        }
    }
    fn release(&mut self,now:Instant){
        if self.hold.take().is_some() && self.offset.0.hypot(self.offset.1)>=4.{
            self.released=Some(now)
        }
    }
    pub fn cancel(&mut self){self.hold=None;self.released=None;self.glance=None;}
    pub fn tick(&mut self,now:Instant,idle:bool,speed:f64)->bool{
        let was=self.active()||self.glance.is_some();
        if self.due.is_none(){self.due=Some(now+Duration::from_secs(60));}
        if let Some((t,_))=self.hold{
            if now.saturating_duration_since(t).as_secs()>30{self.cancel();}
        }
        if let Some(t)=self.released{
            if now.saturating_duration_since(t).as_secs_f64()*speed>=LEN{self.released=None;}
        }
        if !idle||self.active(){self.glance=None;}
        else if self.due.map(|t|now>=t).unwrap_or(false){
            self.glance=Some(now);self.due=Some(now+Duration::from_secs(60));
        }
        if let Some(t)=self.glance{
            if now.saturating_duration_since(t).as_secs_f64()*speed>=2.6{self.glance=None;}
        }
        was||self.active()||self.glance.is_some()
    }
    pub fn look(&self,p:&mut Pose,now:Instant,speed:f64){
        if let Some(start)=self.glance{
            let t=now.saturating_duration_since(start).as_secs_f64()*speed;
            let turn=|u:f64|settings::smooth(u/0.55);
            let dir=turn(t)-2.*turn(t-0.88)+turn(t-1.95);
            p.yaw+=dir*0.52;p.roll-=dir*0.12;
            p.look=(dir, -0.26*dir.abs());
        }
    }
    pub fn sample(&self,now:Instant,speed:f64)->Option<(Point,f64)>{
        if self.held(){Some((self.offset,0.))}
        else{self.released.map(|start|(self.offset,now.saturating_duration_since(start).as_secs_f64()*speed))}
    }
}

pub(super) fn demo(time:f64,x:f64,y:f64)->(Point,f64){
    let u=settings::smooth(time/0.58);
    (((if x<960.{112.}else{-112.})*u,(if y<540.{70.}else{-70.})*u),(time-0.66).max(0.))
}
fn recoil(t:f64)->f64{
    (-7.4*t).exp()*((17.*t).cos()+(7.4/17.)*(17.*t).sin())
}
pub(super) unsafe fn draw(c:P,st:&State,f:motion::Frame,cx:f64,cy:f64,size:f64,offset:Point,t:f64){
    let mut p=f.pose(st);
    let mut dx=offset.0*recoil(t);
    let mut dy=offset.1*recoil(t);
    let jump=((t-1.34)/0.70).clamp(0.,1.);
    let height=(PI*jump).sin().max(0.).powi(2);
    let room=(cy-size*0.52-2.).max(0.);
    let lift=(0.88*size).min(room);
    // Keep the pull direction intact when reaching either screen boundary.
    let (w,h)=expected_size();
    let margin=size*0.5+1.;
    let reach=|v:f64,origin:f64,limit:f64|->f64{
        if v.abs()<0.001{return 1.}
        let available=if v<0.{origin-margin}else{limit-origin-margin};
        (available/v.abs()).clamp(0.,1.)
    };
    let k=reach(dx,cx,w as f64).min(reach(dy,cy,h as f64));
    dx*=k;dy*=k;
    let len=dx.hypot(dy);
    let amp=0.36*(len/120.).tanh()*(1.-settings::smooth(t/0.55));
    if len>0.1{p.stretch=(amp*dx/len,amp*dy/len);}
    p.roll+=dx/305.;
    dy-=height*lift;
    dx+=height*(if cx<960.{1.}else{-1.})*(size*0.88-lift)*0.58;
    if t>0. && t<1.38{
        p.blink=1.;p.spiral=Some(TAU*t*1.65);
        p.roll+=0.16*(t*12.).sin()*(1.-settings::smooth(t/1.38));
        p.zoom+=0.09*(PI*(t/1.38)).sin().powi(2);
    }else if t>=1.38{
        p.roll+=0.13*(jump*TAU).sin()*height;
        p.blink=model::blink(t,1.42,0.095);
        p.zoom+=0.11*height;
    }
    let at=(cx+dx,cy+dy);
    if len>size*0.58 && t<0.65{
        let k=settings::smooth(len/size-0.58)*(1.-settings::smooth(t/0.65));
        let r=size*0.33*k;
        dot(c,cx,cy,r,tint(st.prefs,0.035,0.22,0.82*k));
        cairo_save(c);cairo_translate(c,cx,cy);
        cairo_rotate(c,dy.atan2(dx));
        let mid=len/2.;let waist=r*0.24;
        cairo_new_path(c);cairo_move_to(c,0.,-r);
        cairo_curve_to(c,r,-r,mid*0.55,-waist,mid,-waist);
        cairo_curve_to(c,mid*1.45,-waist,len-r,-r,len,-r);
        cairo_line_to(c,len,r);
        cairo_curve_to(c,len-r,r,mid*1.45,waist,mid,waist);
        cairo_curve_to(c,mid*0.55,waist,r,r,0.,r);
        cairo_close_path(c);color(c,tint(st.prefs,0.045,0.33,k));cairo_fill(c);cairo_restore(c);
    }
    let radius=size*0.5;
    panel(c,at.0-radius,at.1-radius,size,size,radius,st.prefs);
    model::draw(c,at.0,at.1+size*0.03,size*0.348,p,st.prefs);
    if st.voice.listening{motion::badge(c,f,at.0-radius,at.0+radius,at.1,size,w as f64,h as f64);}
}
pub(super) extern "C" fn motion(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    if !st.play.held(){return 0}
    let(mut x,mut y)=(0.,0.);
    if gdk_event_get_coords(event,&mut x,&mut y)!=0{st.play.motion(x,y)}
    1
}}
pub(super) extern "C" fn release(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);let mut b=0;
    if gdk_event_get_button(event,&mut b)==0||b!=3||!st.play.held(){return 0}
    let(mut x,mut y)=(0.,0.);
    if gdk_event_get_coords(event,&mut x,&mut y)!=0{st.play.motion(x,y)}
    st.play.release(Instant::now());gtk_widget_queue_draw(st.window);gtk_widget_queue_draw(st.launcher);
    1
}}
pub(super) extern "C" fn broken(_:P,_:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    if st.play.held(){st.play.cancel();gtk_widget_queue_draw(st.window);gtk_widget_queue_draw(st.launcher);}
    0
}}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn no_drag_no_dizziness(){
        let mut a=Play::default();let n=Instant::now();
        a.start((1.,1.),n);a.motion(3.,1.);a.release(n);assert!(!a.active());
        a.start((4.,4.),n);a.motion(10000.,400.);a.release(n);
        assert!(a.active());assert!(a.offset.0.hypot(a.offset.1)<=165.01);
        a.tick(n+Duration::from_secs(3),true,1.);assert!(!a.active());
        assert_eq!(recoil(0.),1.);assert!(recoil(2.).abs()<0.0001);
    }
    #[test]fn minute(){
        let mut a=Play::default();let t=Instant::now();a.tick(t,true,0.5);
        a.tick(t+Duration::from_secs(59),true,0.5);assert!(a.glance.is_none());
        a.tick(t+Duration::from_secs(60),true,0.5);assert!(a.glance.is_some());
        a.tick(t+Duration::from_secs(61),false,0.5);assert!(a.glance.is_none());
    }
}
