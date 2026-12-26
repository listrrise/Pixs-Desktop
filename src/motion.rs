//! Short exposure on lightweight arrow and drop only. Samples never
//! include desktop pixels, previous text, or the real mouse pointer.
use super::*;
#[link(name="cairo")]
extern "C"{
    fn cairo_push_group(c:P);
    fn cairo_pop_group_to_source(c:P);
    fn cairo_paint_with_alpha(c:P,a:f64);
}
#[derive(Clone,Copy)]
pub(super) struct Frame{
    pub time:Instant,pub width:f64,pub menu:f64,pub side:f64,pub level:f64,
    pub drawer:f64,pub angle:(f64,f64),pub cursor:(f64,f64),pub gaze:(f64,f64),
    pub offset:(f64,f64),pub view:(f64,f64,f64),pub large:bool,
}
fn lerp(a:f64,b:f64,k:f64)->f64{a+(b-a)*k}
fn pair(a:(f64,f64),b:(f64,f64),k:f64)->(f64,f64){(lerp(a.0,b.0,k),lerp(a.1,b.1,k))}
fn shortest(a:f64,b:f64)->f64{
    use std::f64::consts::{PI,TAU};
    (b-a+PI).rem_euclid(TAU)-PI
}
impl Frame{
    pub fn new(st:&State,time:Instant)->Self{
        let (x,y,w,_)=st.studio.view();
        Self{time,width:st.width,menu:st.menu_progress,side:st.mic_side,level:st.mic_level,
             drawer:st.drawer.as_ref().map_or(0.,|d|d.progress),angle:st.studio.angles(),
             cursor:st.cursor,gaze:st.gaze_pose,offset:st.play.sample(time,st.speed()).map_or((0.,0.),|p|p.0),
             view:(x as f64,y as f64,w as f64),large:st.studio.open}
    }
    fn rewind(self,old:Self,k:f64)->Self{
        let dt=self.time.saturating_duration_since(old.time);
        let k=k*(0.014/dt.as_secs_f64().max(0.001)).min(1.);
        Self{time:self.time-dt.mul_f64(k),width:lerp(self.width,old.width,k),
            menu:lerp(self.menu,old.menu,k),side:lerp(self.side,old.side,k),
            level:lerp(self.level,old.level,k),drawer:lerp(self.drawer,old.drawer,k),
            angle:(self.angle.0+shortest(self.angle.0,old.angle.0)*k,lerp(self.angle.1,old.angle.1,k)),
            cursor:pair(self.cursor,old.cursor,k),gaze:pair(self.gaze,old.gaze,k),
            offset:pair(self.offset,old.offset,k),large:self.large,
            view:(lerp(self.view.0,old.view.0,k),lerp(self.view.1,old.view.1,k),lerp(self.view.2,old.view.2,k))}
    }
    pub fn pose(self,st:&State)->Pose{
        let mut p=st.pose(self.time);
        let e=settings::smooth(self.menu);
        p.yaw+=(self.gaze.0-st.gaze_pose.0)*(1.-e)+self.angle.0*e;
        p.pitch+=(self.gaze.1-st.gaze_pose.1)*(1.-e)+self.angle.1*e;
        p.look=((self.gaze.0/0.49).clamp(-1.,1.),(self.gaze.1/0.34).clamp(-1.,1.));
        p
    }
    pub fn recent(self,old:Option<Self>)->Option<Self>{
        old.filter(|o|self.large==o.large&&self.time.saturating_duration_since(o.time).as_millis()<75)
    }
}
pub(super) unsafe fn expose(c:P,now:Frame,old:Option<Frame>,bounds:(f64,f64,f64,f64),mut paint:impl FnMut(Frame)){
    let Some(prev)=now.recent(old) else {paint(now);return};
    static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(||std::env::var("PIXS_BLUR").as_deref()!=Ok("0")){
        paint(now);return
    }
    let (x,y,w,h)=bounds;
    cairo_save(c);rounded(c,x,y,w,h,0.);cairo_clip(c);
    cairo_push_group(c);
    // ADD sums premultiplied samples, avoiding dark edges and opaque trails.
    let samples:&[(f64,f64)]=&[(0.42,0.28),(0.,0.72)];
    for &(k,weight) in samples{
        cairo_push_group(c);cairo_set_operator(c,2);
        paint(now.rewind(prev,k));
        cairo_pop_group_to_source(c);
        cairo_set_operator(c,12); // CAIRO_OPERATOR_ADD
        cairo_paint_with_alpha(c,weight);
    }
    cairo_pop_group_to_source(c);cairo_set_operator(c,2);cairo_paint(c);cairo_restore(c);
}
fn switch_side(active:Option<Reaction>)->bool{matches!(active,Some(Reaction::Type|Reaction::Screen))}
pub(super) fn right(st:&State)->bool{
    let active=st.reaction.map(|r|r.0).or_else(||match st.preview{
        Some(Preview{kind:TestKind::Action(k),started:Some(_),..})=>Some(k),_=>None
    });
    switch_side(active)
}
pub(super) unsafe fn mic(c:P,x:f64,y:f64,level:f64,alpha:f64){
    dot(c,x,y,10.5,[0.95,0.95,1.,0.14*alpha]);
    dot(c,x,y,10.,[0.006,0.006,0.009,alpha]);
    dot(c,x,y,4.0+level*1.65,[1.,0.785,0.065,alpha]);
}
pub(super) unsafe fn badge(c:P,f:Frame,left:f64,right:f64,y:f64,sz:f64,w:f64,h:f64){
    let u=settings::smooth(f.side);
    let x=lerp(left-15.,right+15.,u);
    let d=sz*0.5+15.;
    let arc=if y>d+12.{-d}else{d};
    let y=y+arc*(u*std::f64::consts::PI).sin();
    mic(c,x.clamp(11.,w-11.),y.clamp(11.,h-11.),f.level,1.);
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn indicator_sides_and_space(){
        assert!(!switch_side(None));
        for r in [Reaction::Screen,Reaction::Type]{assert!(switch_side(Some(r)));}
        for r in [Reaction::Click,Reaction::Key,Reaction::Move]{assert!(!switch_side(Some(r)));}
        for i in 0..5{for pos_x in [0,500,1000]{
            let p=Prefs{voice_input:true,size_index:i,pos_x,..Prefs::default()};
            let (x,_,_,_)=settings::placement(p,1920,1080);
            assert!(x>=26&&x+p.size()+26<=1920);
        }}
    }
    #[test]fn no_wrap_streak(){
        assert!((shortest(6.28,0.01)-0.0131853).abs()<0.00001);
    }
}
