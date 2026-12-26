//! Drawing only. These layers do not own an input surface.
use super::*;

#[link(name="cairo")]
extern "C" {
    fn cairo_pattern_create_linear(x:f64,y:f64,x2:f64,y2:f64)->P;
    fn cairo_pattern_add_color_stop_rgba(p:P,offset:f64,r:f64,g:f64,b:f64,a:f64);
    fn cairo_set_source(c:P,p:P);
    fn cairo_pattern_destroy(p:P);
    fn cairo_set_line_join(c:P,mode:i32);
}
unsafe fn gradient(c:P,pat:P,from:[f64;4],to:[f64;4]){
    for (i,col) in [from,to].into_iter().enumerate(){
        cairo_pattern_add_color_stop_rgba(pat,i as f64,col[0],col[1],col[2],col[3]);
    }
    cairo_set_source(c,pat);
    cairo_pattern_destroy(pat);
}
pub(super) unsafe fn surface(c:P,x:f64,y:f64,w:f64,h:f64,r:f64,p:Prefs){
    cairo_save(c);
    rounded(c,x+0.5,y+0.5,w-1.,h-1.,r);
    gradient(c,cairo_pattern_create_linear(x,y,x+w*0.4,y+h),
        tint(p,0.034,0.115,0.99),tint(p,0.016,0.036,0.99));
    cairo_fill_preserve(c);
    gradient(c,cairo_pattern_create_linear(x,y,x,y+h),tint(p,0.52,0.46,0.37),tint(p,0.18,0.35,0.18));
    cairo_set_line_width(c,0.9);cairo_stroke(c);cairo_restore(c);
}

pub(super) unsafe fn arrow(c:P,x:f64,y:f64,p:Prefs){
    cairo_save(c);cairo_translate(c,x,y);
    cairo_set_line_join(c,1);
    cairo_new_path(c);
    cairo_move_to(c,0.,0.);cairo_line_to(c,12.4,8.2);
    cairo_line_to(c,7.3,9.3);cairo_line_to(c,4.2,14.4);cairo_close_path(c);
    color(c,[0.,0.,0.,0.86]);cairo_set_line_width(c,3.0);cairo_stroke_preserve(c);
    gradient(c,cairo_pattern_create_linear(0.,0.,7.,13.),tint(p,0.36,0.64,1.),tint(p,0.02,0.94,1.));
    cairo_fill_preserve(c);color(c,[1.,1.,1.,0.86]);cairo_set_line_width(c,0.85);cairo_stroke(c);
    cairo_restore(c);
}

// A damped spring with an exact time step. A second event inherits the velocity.
pub(super) fn spring(value:f64,velocity:&mut f64,target:f64,dt:f64)->f64{
    let displacement=value-target;
    let (sn,cs)=(11.*dt).sin_cos();
    let falloff=(-15.*dt).exp();
    let b=(*velocity+15.*displacement)/11.;
    let dx=falloff*(displacement*cs+b*sn);
    *velocity=falloff*11.*(b*cs-displacement*sn)-15.*dx;
    if dx.abs()<0.10&&velocity.abs()<1.5{*velocity=0.;target}else{target+dx}
}
fn phase(t:f64,from:f64,to:f64)->f64{settings::smooth((t-from)/(to-from))}

pub(super) unsafe fn drop_card(c:P,st:&State,reply:&str,t:f64,cx:f64,rest:f64,top:f64,sz:f64,w:f64,h:f64){
    let body=layout(c,reply,13.,Some(244),Some(300));
    let (bw,bh)=measure(body);
    let full_w=(bw as f64+36.).clamp(110.,280.);
    let full_h=(bh as f64+30.).max(46.);
    // Follow the jump only until the bead breaks free. Choose a stable side.
    let above=rest+sz+full_h+26.>h;
    let top=rest+(top-rest)*(1.-phase(t,0.28,0.55));
    let direction=if above{-1.}else{1.};
    let edge=if above{top}else{top+sz};
    // First a round bead is pulled out, then the bridge thins and breaks.
    let travel=phase(t,0.,0.55);
    let swell=phase(t,0.04,0.37);
    let grow=phase(t,0.38,0.89);
    let bounce=phase(t,0.65,0.83)*(1.-phase(t,0.83,1.));
    let diameter=7.+16.*swell;
    let width=diameter+(full_w-diameter)*grow+4.*bounce;
    let height=diameter+(full_h-diameter)*phase(t,0.46,0.91)+2.*bounce;
    let gap= -7.+25.*travel-7.*phase(t,0.54,0.98);
    let x=(cx-width/2.).clamp(4.,(w-width-4.).max(4.));
    let y=if above{edge-gap-height}else{edge+gap};
    let neck=1.-phase(t,0.21,0.42);
    if neck>0.001 {
        // A monotone cubic on each side avoids loops when the bead is still
        // inside the launcher. Each endpoint stays inside its own circle.
        let start=edge-4.*direction;
        let end=y+height*0.5;
        let mid=(end+start)*0.5;
        let d=(end-start)*0.20;
        let base=(sz*0.25).min(11.)*neck.sqrt();
        let lip=(diameter*0.42).min(9.)*neck.sqrt();
        let waist=base.min(lip)*0.72*neck;
        cairo_new_path(c);cairo_move_to(c,cx-base,start);
        cairo_curve_to(c,cx-base,start+d,cx-waist,mid-d,cx-waist,mid);
        cairo_curve_to(c,cx-waist,mid+d,cx-lip,end-d,cx-lip,end);
        cairo_line_to(c,cx+lip,end);
        cairo_curve_to(c,cx+lip,end-d,cx+waist,mid+d,cx+waist,mid);
        cairo_curve_to(c,cx+waist,mid-d,cx+base,start+d,cx+base,start);
        cairo_close_path(c);color(c,tint(st.prefs,0.024,0.085,1.));cairo_fill(c);
    }
    let radius=height.min(width).min(42.)*0.5;
    surface(c,x,y,width,height,radius,st.prefs);
    cairo_save(c);rounded(c,x,y,width,height,radius);cairo_clip(c);
    let alpha=phase(t,0.64,0.98);
    if alpha>0.{
        show(c,body,x+(width-bw as f64)*0.5,y+(height-bh as f64)*0.5+direction*4.*(1.-alpha),alpha);
    }
    cairo_restore(c);g_object_unref(body);
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn spring_settles(){
        let mut v=0.;let mut w=34.;
        for _ in 0..120{w=spring(w,&mut v,160.,1./60.);}
        assert_eq!(w,160.);assert_eq!(v,0.);
    }
}
