//! Small software-rendered 3D mascot. All vertices are in model space;
//! rotation, perspective, depth ordering and lighting are evaluated each frame.
use super::{P, color, cairo_move_to, cairo_line_to, cairo_close_path, cairo_new_path,
    cairo_fill_preserve, cairo_set_line_width, cairo_stroke};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
struct V(f64,f64,f64);
impl V {
    fn add(self,b:Self)->Self { Self(self.0+b.0,self.1+b.1,self.2+b.2) }
    fn sub(self,b:Self)->Self { Self(self.0-b.0,self.1-b.1,self.2-b.2) }
    fn mul(self,k:f64)->Self { Self(self.0*k,self.1*k,self.2*k) }
    fn dot(self,b:Self)->f64 { self.0*b.0+self.1*b.1+self.2*b.2 }
    fn cross(self,b:Self)->Self { Self(self.1*b.2-self.2*b.1,self.2*b.0-self.0*b.2,self.0*b.1-self.1*b.0) }
    fn unit(self)->Self { let l=self.dot(self).sqrt(); if l<1e-8 {Self(0.,0.,0.)}else{self.mul(1./l)} }
}
#[derive(Clone,Copy,Debug,Default)]
pub struct Pose {pub yaw:f64,pub pitch:f64,pub roll:f64,pub lift:f64,pub zoom:f64,pub blink:f64}
impl Pose {
    pub fn neutral()->Self {Self{yaw:0.13,pitch:-0.07,roll:0.035,lift:0.,zoom:1.,blink:1.}}
    fn rotate(self,V(x,y,z):V)->V {
        let (s,c)=self.yaw.sin_cos();let(x,z)=(c*x+s*z,-s*x+c*z);
        let(s,c)=self.pitch.sin_cos();let(y,z)=(c*y-s*z,s*y+c*z);
        let(s,c)=self.roll.sin_cos();V(c*x-s*y,s*x+c*y,z)
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Reaction{Move,Click,DoubleClick,Scroll,Type,Key,Screen}
impl Reaction {
    pub fn parse(s:&str)->Option<Self>{Some(match s{
        "move"=>Self::Move,"click"=>Self::Click,"double_click"=>Self::DoubleClick,
        "scroll"=>Self::Scroll,"type"=>Self::Type,"key"=>Self::Key,"screen"=>Self::Screen,_=>return None})}
    pub fn duration(self)->f64 {match self{Self::Move=>0.75,Self::Click=>0.45,Self::DoubleClick=>0.65,Self::Scroll=>0.85,Self::Type=>1.15,Self::Key=>0.6,Self::Screen=>1.25}}
    pub fn apply(self,p:&mut Pose,t:f64) {
        let u=(t/self.duration()).clamp(0.,1.);let u=u*u*u*(u*(6.*u-15.)+10.);let e=(PI*u).sin().powi(2);
        match self {
            Self::Move=>{p.yaw+=0.65*e;p.roll-=0.22*e;}
            Self::Click=>{p.lift+=4.*e;p.zoom+=0.10*e;p.blink=1.-0.88*e.powi(6);}
            Self::DoubleClick=>{p.lift+=4.5*(TAU*u).sin().powi(2)*e;p.blink=1.-0.90*(TAU*u).sin().abs().powi(5);}
            Self::Scroll=>{p.pitch+=0.7*(TAU*u).sin()*e;p.roll+=0.38*e;}
            Self::Type=>{p.roll+=0.26*(TAU*3.*u).sin()*e;p.lift+=1.8*(TAU*3.*u).sin().powi(2)*e;p.blink=1.-0.65*(TAU*2.*u).sin().abs().powi(8);}
            Self::Key=>{p.pitch-=0.40*e;p.zoom+=0.13*e;p.blink=1.-0.8*e.powi(8);}
            Self::Screen=>{p.yaw+=0.72*(TAU*u).sin()*e;p.pitch+=0.23*e;p.zoom+=0.09*e;}
        }
    }
}
pub const CELEBRATION_LEN:f64=2.15;
pub const VARIANTS:u8=6;
pub fn celebration(p:&mut Pose,t:f64,variant:u8){
    let u=(t/CELEBRATION_LEN).clamp(0.,1.);let e=(PI*u).sin().powi(2);
    let turn=TAU*(u*u*u*(u*(6.*u-15.)+10.));
    match variant%VARIANTS{
        0=>{p.yaw+=turn;p.lift+=5.*e;p.roll+=0.22*e;}
        1=>{p.yaw-=turn;p.lift+=3.*e;p.pitch+=0.48*e;}
        2=>{p.roll+=turn;p.lift+=6.*e;p.yaw+=0.35*e;}
        3=>{p.pitch-=turn;p.lift+=4.*e;p.roll-=0.28*e;}
        4=>{p.yaw+=turn;p.roll-=0.65*(TAU*u).sin()*e;p.lift+=5.*e;}
        _=>{p.yaw-=turn;p.roll+=0.9*e;p.lift+=6.*(TAU*u).sin().powi(2)*e;}
    }
    p.zoom+=0.15*e;
    // Two actual eyelid compressions, offset for each trick.
    let center=0.16+0.025*(variant%3) as f64;
    p.blink=blink(u,center,0.07).min(blink(u,0.84,0.09));
}
pub fn blink(t:f64,center:f64,half:f64)->f64{
    let x=((t-center).abs()/half).clamp(0.,1.);
    0.06+0.94*x*x*(3.-2.*x)
}
pub fn random_next(seed:&mut u64,previous:u8)->u8{
    // Local non-cryptographic PRNG; no network or new dependencies.
    *seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;
    let n=(*seed%(VARIANTS as u64-1)) as u8;
    if n>=previous{n+1}else{n}
}
type Rgb=[f64;3];
struct Face { points:Vec<V>, normal:V, rgb:Rgb, shiny:f64 }
fn face(out:&mut Vec<Face>,points:Vec<V>,outside:V,rgb:Rgb,shiny:f64){
    let mut normal=points[1].sub(points[0]).cross(points[2].sub(points[0])).unit();
    if normal.dot(normal)<0.1 {normal=points[2].sub(points[0]).cross(points[3.min(points.len()-1)].sub(points[0])).unit();}
    if normal.dot(normal)<0.1{return}
    if normal.dot(outside)<0.{normal=normal.mul(-1.);}
    out.push(Face{points,normal,rgb,shiny});
}
fn spow(v:f64,p:f64)->f64{v.signum()*v.abs().powf(p)}
fn ellipsoid(out:&mut Vec<Face>,center:V,r:V,p:f64,rgb:Rgb,shiny:f64,steps:usize,rings:usize,roll:f64){
    let sample=|i:usize,j:usize|{
        let a=-PI/2.+PI*i as f64/rings as f64;let b=TAU*j as f64/steps as f64;
        let x=r.0*spow(a.cos(),p)*spow(b.cos(),p);
        let y=r.1*spow(a.sin(),p);
        let z=r.2*spow(a.cos(),p)*spow(b.sin(),p);
        let(s,c)=roll.sin_cos();center.add(V(c*x-s*y,s*x+c*y,z))
    };
    for i in 0..rings{for j in 0..steps{
        let v=vec![sample(i,j),sample(i+1,j),sample(i+1,j+1),sample(i,j+1)];
        let outward=v.iter().fold(V(0.,0.,0.),|a,&b|a.add(b)).mul(0.25).sub(center);
        face(out,v,outward,rgb,shiny);
    }}
}
fn band(out:&mut Vec<Face>){
    let sample=|i:usize,j:usize|{
        let a=PI*i as f64/22.;let b=TAU*j as f64/8.;
        let c=V(1.05*a.cos(),0.05+1.18*a.sin(),-0.015);
        c.add(V(a.cos()*0.077*b.cos(),a.sin()*0.077*b.cos(),0.095*b.sin()))
    };
    for i in 0..22{for j in 0..8{
        let v=vec![sample(i,j),sample(i+1,j),sample(i+1,j+1),sample(i,j+1)];
        let a=PI*(i as f64+0.5)/22.;let c=V(1.05*a.cos(),0.05+1.18*a.sin(),-0.015);
        let outward=v.iter().fold(V(0.,0.,0.),|a,&b|a.add(b)).mul(0.25).sub(c);
        face(out,v,outward,[0.95,0.95,0.99],0.26);
    }}
}
fn star(out:&mut Vec<Face>,x:f64,y:f64,z:f64,r:f64,blink:f64){
    let mut points=Vec::new();
    for i in 0..8{let a=PI/2.+i as f64*PI/4.;let k=if i%2==0{r}else{r*0.34};
        points.push(V(x+a.cos()*k,y+a.sin()*k*blink,z));}
    out.push(Face{points,normal:V(0.,0.,1.),rgb:[1.,1.,1.],shiny:0.});
}
pub unsafe fn draw(c:P,cx:f64,cy:f64,size:f64,pose:Pose,prefs:crate::settings::Prefs){
    let headphones=prefs.headphones;
    let mut mesh=Vec::with_capacity(1500);
    let (power,roll)=match prefs.shape{1=>(1.0,0.),2=>(0.43,0.),_=>(0.43,0.67)};
    let rgb=match prefs.palette{1=>[0.18,0.65,0.95],2=>[0.95,0.30,0.57],3=>[0.14,0.80,0.55],4=>[0.99,0.67,0.21],_=>[0.60,0.28,0.96]};
    ellipsoid(&mut mesh,V(0.,-0.08,0.),V(0.86,0.91,0.68),power,rgb,0.30,36,24,roll);
    match prefs.accessory{
        1=>{for side in [-1.,1.]{ellipsoid(&mut mesh,V(side*0.67,0.77,0.24),V(0.24,0.32,0.18),0.75,rgb,0.2,16,12,side*0.3);}},
        2=>{ellipsoid(&mut mesh,V(0.,0.92,0.),V(0.07,0.24,0.07),1.,[0.80,0.78,0.94],0.2,12,8,0.);
            ellipsoid(&mut mesh,V(0.,1.17,0.),V(0.16,0.16,0.16),1.,[0.98,0.82,0.30],0.3,16,12,0.);},
        _=>{}
    }
    if headphones{band(&mut mesh);}
    for side in [-1.,1.]{
        if headphones{ellipsoid(&mut mesh,V(side*1.01,-0.10,0.06),V(0.20,0.35,0.26),0.63,[0.90,0.91,0.98],0.25,14,10,-side*0.14);
        ellipsoid(&mut mesh,V(side*0.91,-0.10,0.06),V(0.11,0.28,0.25),0.8,[0.54,0.51,0.62],0.1,12,8,-side*0.14);}
        let x=side*0.34;let ey=0.03;let b=pose.blink.clamp(0.06,1.);
        ellipsoid(&mut mesh,V(x,ey,0.67),V(0.205,0.287*b,0.108),0.86,[0.075,0.065,0.10],0.07,16,12,0.);
        if b>0.17{
            star(&mut mesh,x-0.035,ey+0.105*b,0.781,0.146,b);
            star(&mut mesh,x+0.068,ey-0.085*b,0.782,0.056,b);
        }
    }
    let light=V(-0.49,0.65,0.70).unit();
    let mut faces:Vec<(f64,Vec<V>,[f64;4])>=Vec::new();
    for f in mesh{
        let n=pose.rotate(f.normal);
        let points:Vec<V>=f.points.into_iter().map(|v|pose.rotate(v)).collect();
        let mid=points.iter().fold(V(0.,0.,0.),|a,&b|a.add(b)).mul(1./points.len() as f64);
        if n.dot(V(0.,0.,5.).sub(mid))<=0. {continue}
        let diff=n.dot(light).max(0.);
        let spec=n.dot(V(-0.27,0.36,0.89).unit()).max(0.).powi(16)*f.shiny;
        let shade=0.48+0.52*diff;
        let rgb=[(f.rgb[0]*shade+spec).min(1.),(f.rgb[1]*shade+spec).min(1.),(f.rgb[2]*shade+spec).min(1.),1.];
        faces.push((mid.2,points,rgb));
    }
    faces.sort_by(|a,b|a.0.total_cmp(&b.0));
    let project=|V(x,y,z):V|{let k=size*pose.zoom*5./(5.-z);(cx+x*k,cy-pose.lift-y*k)};
    for (_,points,rgb) in faces{
        cairo_new_path(c);let(x,y)=project(points[0]);cairo_move_to(c,x,y);
        for &v in &points[1..]{let(x,y)=project(v);cairo_line_to(c,x,y);}
        cairo_close_path(c);color(c,rgb);cairo_fill_preserve(c);
        // Same-colour subpixel stroke seals anti-aliased tessellation seams.
        cairo_set_line_width(c,0.45);cairo_stroke(c);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn rotations_preserve_length(){let p=Pose{yaw:0.76,pitch:1.2,roll:-2.2,..Pose::neutral()};let v=V(1.,2.,3.);assert!((p.rotate(v).dot(p.rotate(v))-14.).abs()<1e-9);}
    #[test]fn all_tricks_finish_neutral(){for v in 0..VARIANTS{let mut p=Pose::neutral();celebration(&mut p,CELEBRATION_LEN,v);let q=p.rotate(V(0.,0.,1.));let n=Pose::neutral().rotate(V(0.,0.,1.));assert!(q.sub(n).dot(q.sub(n))<1e-9);assert!((p.blink-1.).abs()<1e-9);}}
    #[test]fn never_repeat_variant(){let mut s=12345;let mut prev=0;for _ in 0..100{let n=random_next(&mut s,prev);assert!(n<VARIANTS&&n!=prev);prev=n;}}
    #[test]fn reactions_return_to_rest(){for name in ["move","click","double_click","scroll","type","key","screen"]{let r=Reaction::parse(name).unwrap();let mut p=Pose::neutral();r.apply(&mut p,r.duration());assert!((p.yaw-0.13).abs()<1e-9);assert!((p.blink-1.).abs()<1e-9);}}
}
