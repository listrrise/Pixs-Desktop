//! GPU counterpart of model::software. No network crates or privileged device access.
use super::*;
use std::cell::RefCell;
use std::time::Instant;
use std::ptr;
use crate::settings::Prefs;

extern "C" {
    fn pixs_gl_ready()->i32;
    fn pixs_gl_draw(vertices:*const f32,count:i32,side:i32,poses:*const f32,samples:i32,out:*mut u8)->i32;
}
type Vertex=[f32;10];
fn triangles((mesh,first_eye):(Vec<Face>,usize))->Vec<Vertex>{
    let mut out=Vec::with_capacity(mesh.len()*6);
    for (index,f) in mesh.into_iter().enumerate(){
        let material=if index<first_eye{f.shiny}else if f.shiny==0.{-1.}else{-2.};
        let n=f.points.len();
        if n<3{continue}
        let vertex=|v:V,t:V|->Vertex{
            [v.0 as f32,v.1 as f32,v.2 as f32,t.0 as f32,t.1 as f32,t.2 as f32,
             f.rgb[0] as f32,f.rgb[1] as f32,f.rgb[2] as f32,material as f32]
        };
        let at=|i:usize|vertex(f.points[i],f.normals.get(i).copied().unwrap_or(f.normal));
        let a=if n>4{
            let center=f.points.iter().fold(V(0.,0.,0.),|a,&b|a.add(b)).mul(1./n as f64);
            vertex(center,f.normal)
        }else{at(0)};
        for j in (if n>4{0}else{1})..(if n>4{n}else{n-1}){
            out.extend_from_slice(&[a,at(j),at((j+1)%n)]);
        }
    }
    out
}
#[derive(Clone,Copy,PartialEq)]
struct Shape{prefs:Prefs,spiral:Option<f64>}
#[derive(Clone,Copy)]
struct Snapshot{p:Pose,x:f64,y:f64,scale:f64,at:Instant}
struct Cache{
    shape:Option<Shape>,last:Option<Snapshot>,image:P,side:i32,blurred:bool,blur:bool,
}
impl Drop for Cache{
    fn drop(&mut self){if !self.image.is_null(){unsafe{cairo_surface_destroy(self.image)}}}
}
thread_local!{
    static CACHE:RefCell<Cache>=RefCell::new(Cache{
        shape:None,last:None,image:ptr::null_mut(),side:0,blurred:false,
        blur:std::env::var("PIXS_BLUR").as_deref()!=Ok("0")
    });
}
fn delta(a:f64,b:f64)->f64{(a-b+PI).rem_euclid(TAU)-PI}
fn shutter(cur:Snapshot,prev:Option<Snapshot>,radius:f64)->([[f32;12];4],usize){
    let old=prev.unwrap_or(cur);
    let elapsed=cur.at.saturating_duration_since(old.at).as_secs_f64();
    let dx=old.x-cur.x;let dy=old.y-cur.y;
    let a=delta(old.p.yaw,cur.p.yaw);let b=delta(old.p.pitch,cur.p.pitch);
    let c=delta(old.p.roll,cur.p.roll);
    let turn=a.abs()+b.abs()+c.abs();
    let travel=dx.hypot(dy);
    let zoom=old.scale-cur.scale;
    let blink=if cur.p.spiral.is_some(){1.}else{cur.p.blink.clamp(0.06,1.)};
    let eyelid=if cur.p.spiral.is_some(){0.}else{old.p.blink-blink};
    let speed=travel+cur.scale*(turn+eyelid.abs()*0.32)+zoom.abs();
    let mut exposure=(0.010/elapsed.max(0.001)).min(0.72);
    if elapsed>0.075||travel>76.||turn>1.8||zoom.abs()>16.{exposure=0.;}
    exposure=exposure.min(7./speed.max(0.1));
    let samples:usize=if speed*exposure<0.44{1}else if speed*exposure<2.1{2}else{4};
    let mut poses=[[0.0_f32;12];4];
    for (i,p) in poses.iter_mut().enumerate().take(samples){
        let t=exposure*i as f64/(samples-1).max(1) as f64;
        let weight=match samples{1=>1.,2=>[0.66,0.34][i],_=>[0.37,0.28,0.21,0.14][i]};
        *p=[(cur.p.yaw+a*t) as f32,(cur.p.pitch+b*t) as f32,(cur.p.roll+c*t) as f32,
            cur.p.stretch.0 as f32,cur.p.stretch.1 as f32,((cur.scale+zoom*t)/radius) as f32,
            (dx*t/radius) as f32,(dy*t/radius) as f32,weight,
            (cur.p.look.0+t*(old.p.look.0-cur.p.look.0)) as f32,
            (cur.p.look.1+t*(old.p.look.1-cur.p.look.1)) as f32,(blink+t*eyelid) as f32];
    }
    (poses,samples)
}
pub(super) unsafe fn render(c:P,x:f64,y:f64,size:f64,pose:Pose,prefs:Prefs)->bool{
    if pixs_gl_ready()==0{return false}
    CACHE.with(|cell|{
        let mut cache=cell.borrow_mut();
        let cur=Snapshot{p:pose,x,y:y-pose.lift,scale:size*pose.zoom,at:Instant::now()};
        let key=Shape{prefs,spiral:pose.spiral};
        let dirty=cache.shape!=Some(key);
        let half=(cur.scale*(1.60+pose.stretch.0.hypot(pose.stretch.1)*1.7)).ceil()+9.;
        let side=half as i32*2;
        let (poses,n)=shutter(cur,if cache.blur{cache.last}else{None},half);
        let reuse=!dirty && !cache.blurred && n==1 && cache.side==side &&
            cache.last.is_some_and(|last|last.scale==cur.scale && last.p.yaw==pose.yaw &&
                last.p.blink==pose.blink && last.p.look==pose.look && last.p.pitch==pose.pitch && last.p.roll==pose.roll && last.p.stretch==pose.stretch);
        if !reuse{
            if cache.side!=side{
                let target=cairo_image_surface_create(0,side,side);
                if cairo_surface_status(target)!=0||cairo_image_surface_get_stride(target)!=side*4{
                    cairo_surface_destroy(target);return false
                }
                if !cache.image.is_null(){cairo_surface_destroy(cache.image);}
                cache.image=target;cache.side=side;
            }
            let vertices=if dirty{triangles(build_mesh(Pose{look:(0.,0.),blink:1.,..pose},prefs))}else{Vec::new()};
            cairo_surface_flush(cache.image);
            let dst=cairo_image_surface_get_data(cache.image);
            if pixs_gl_draw(vertices.as_ptr().cast::<f32>(),vertices.len() as i32,side,
                poses.as_ptr().cast::<f32>(),n as i32,dst)==0{return false}
            cairo_surface_mark_dirty(cache.image);cache.shape=Some(key);
        }
        cache.last=Some(cur);cache.blurred=n>1;
        cairo_save(c);
        crate::rounded(c,cur.x-half,cur.y-half,side as f64,side as f64,0.);
        crate::cairo_clip(c);
        cairo_set_source_surface(c,cache.image,cur.x-half,cur.y-half);
        cairo_paint(c);cairo_restore(c);
        true
    })
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn shutter_rest_and_motion(){
        let a=Snapshot{p:Pose::neutral(),x:0.,y:0.,scale:15.,at:Instant::now()};
        let mut b=a;b.at+=std::time::Duration::from_millis(16);
        assert_eq!(shutter(b,Some(a),32.).1,1);
        b.p.yaw+=0.7;
        let (v,n)=shutter(b,Some(a),32.);
        assert_eq!(n,4);assert!((v.iter().map(|p|p[8]).sum::<f32>()-1.).abs()<0.001);
        b.x=400.;assert_eq!(shutter(b,Some(a),32.).1,1);
    }
}
