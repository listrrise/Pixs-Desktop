//! Shared mesh for GPU and CPU drawing. All vertices are in model space;
//! rotation, perspective, depth ordering and lighting are evaluated each frame.
use super::{P,cairo_save,cairo_restore,cairo_paint};
#[link(name="cairo")]
extern "C" {
    fn cairo_image_surface_create(format:i32,width:i32,height:i32)->P;
    fn cairo_surface_status(s:P)->i32;
    fn cairo_surface_flush(s:P);
    fn cairo_image_surface_get_data(s:P)->*mut u8;
    fn cairo_image_surface_get_stride(s:P)->i32;
    fn cairo_surface_mark_dirty(s:P);
    fn cairo_set_source_surface(c:P,s:P,x:f64,y:f64);
    fn cairo_surface_destroy(s:P);
}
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
pub struct Pose {pub yaw:f64,pub pitch:f64,pub roll:f64,pub lift:f64,pub zoom:f64,pub blink:f64,pub look:(f64,f64),pub spiral:Option<f64>,pub stretch:(f64,f64)}
impl Pose {
    pub fn neutral()->Self {Self{yaw:0.13,pitch:-0.07,roll:0.035,lift:0.,zoom:1.,blink:1.,look:(0.,0.),spiral:None,stretch:(0.,0.)}}
    fn rotate(self,V(x,y,z):V)->V {
        let (s,c)=self.yaw.sin_cos();let(x,z)=(c*x+s*z,-s*x+c*z);
        let(s,c)=self.pitch.sin_cos();let(y,z)=(c*y-s*z,s*y+c*z);
        let(s,c)=self.roll.sin_cos();V(c*x-s*y,s*x+c*y,z)
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Reaction{Move,Drag,Click,DoubleClick,Scroll,Type,Key,Screen}
impl Reaction {
    pub fn parse(s:&str)->Option<Self>{Some(match s{
        "move"=>Self::Move,"drag"=>Self::Drag,"click"=>Self::Click,"double_click"=>Self::DoubleClick,
        "scroll"=>Self::Scroll,"type"=>Self::Type,"key"=>Self::Key,"screen"=>Self::Screen,_=>return None})}
    pub fn duration(self)->f64 {match self{Self::Drag=>1.15,Self::Move=>0.75,Self::Click=>0.45,Self::DoubleClick=>0.65,Self::Scroll=>0.85,Self::Type=>1.15,Self::Key=>0.6,Self::Screen=>1.25}}
    pub fn apply(self,p:&mut Pose,t:f64) {
        let u=(t/self.duration()).clamp(0.,1.);let u=u*u*u*(u*(6.*u-15.)+10.);let e=(PI*u).sin().powi(2);
        match self {
            Self::Drag=>{p.yaw+=0.38*e;p.pitch+=0.19*e;p.roll-=0.36*e;p.lift+=2.1*e;p.blink*=1.-0.29*e;}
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
struct Face { normals:Vec<V>, points:Vec<V>, normal:V, rgb:Rgb, shiny:f64 }
fn face(out:&mut Vec<Face>,points:Vec<V>,outside:V,rgb:Rgb,shiny:f64){
    let mut normal=points[1].sub(points[0]).cross(points[2].sub(points[0])).unit();
    if normal.dot(normal)<0.1 {normal=points[2].sub(points[0]).cross(points[3.min(points.len()-1)].sub(points[0])).unit();}
    if normal.dot(normal)<0.1{return}
    if normal.dot(outside)<0.{normal=normal.mul(-1.);}
    out.push(Face{normals:Vec::new(),points,normal,rgb,shiny});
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
        let n=out.len();
        face(out,v,outward,rgb,shiny);
        if out.len()>n {
            // Gradient of the implicit superellipsoid, rotated back into model space.
            let (sn,cs)=roll.sin_cos();
            let exp=2./p-1.;
            let normals=out[n].points.iter().map(|&v|{
                let V(x,y,z)=v.sub(center);
                let nx=spow((cs*x+sn*y)/r.0,exp)/r.0;
                let ny=spow((-sn*x+cs*y)/r.1,exp)/r.1;
                V(cs*nx-sn*ny,sn*nx+cs*ny,spow(z/r.2,exp)/r.2).unit()
            }).collect();
            out[n].normals=normals;
        }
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
    out.push(Face{normals:Vec::new(),points,normal:V(0.,0.,1.),rgb:[1.,1.,1.],shiny:0.});
}
// A single smooth ring. The old overlapping beads created broken highlights
// as they crossed each other at grazing angles.
fn halo(mesh:&mut Vec<Face>,gold:Rgb){
    let sample=|i:usize,j:usize|{
        let (sa,ca)=(TAU*i as f64/56.).sin_cos();
        let (sb,cb)=(TAU*j as f64/10.).sin_cos();
        let normal=V(ca*cb-0.11*sb,sb+0.11*ca*cb,sa*cb).unit();
        (V(0.62*ca,1.19+0.07*ca,0.53*sa).add(normal.mul(0.055)),normal)
    };
    for i in 0..56{for j in 0..10{
        let corners=[sample(i,j),sample(i+1,j),sample(i+1,j+1),sample(i,j+1)];
        let normal=corners.iter().fold(V(0.,0.,0.),|a,t|a.add(t.1)).unit();
        mesh.push(Face{points:corners.iter().map(|t|t.0).collect(),
            normals:corners.iter().map(|t|t.1).collect(),normal,rgb:gold,shiny:0.34});
    }}
}
fn ornaments(mesh:&mut Vec<Face>,kind:usize){
    let gold=[1.,0.74,0.17];let pink=[1.,0.25,0.49];let pearl=[0.99,0.95,1.];
    if kind==7{halo(mesh,gold);return}
    let mut part=|at:V,r:V,mat:Rgb,angle:f64|ellipsoid(mesh,at,r,0.79,mat,0.32,16,10,angle);
    match kind {
        4=>{
            part(V(0.,0.88,0.26),V(0.52,0.13,0.27),gold,0.);
            for k in [-1.,0.,1.]{
                let x=k*0.39;
                part(V(x,1.04,0.27),V(0.118,0.24,0.12),gold,-k*0.29);
                part(V(x*1.14,1.25,0.26),V(0.085,0.085,0.085),pearl,0.);
            }
            part(V(0.,0.89,0.53),V(0.10,0.10,0.055),pink,PI/4.);
        }
        5=>{
            for k in [-1.,1.]{
                part(V(0.42+k*0.26,0.79+k*0.06,0.45),V(0.24,0.215,0.107),pink,0.2+k*0.32);
            }
            part(V(0.42,0.79,0.55),V(0.13,0.13,0.11),[1.,0.65,0.76],0.);
        }
        6=>{
            part(V(0.,0.95,0.12),V(0.041,0.26,0.041),[0.29,0.65,0.21],0.);
            part(V(-0.2,1.16,0.17),V(0.27,0.119,0.085),[0.52,0.97,0.22],-0.44);
            part(V(0.2,1.08,0.18),V(0.26,0.12,0.085),[0.21,0.81,0.35],0.40);
        }
        8=>{
            part(V(0.,0.72,0.02),V(0.76,0.40,0.64),[0.16,0.41,0.99],-0.12);
            part(V(0.11,0.60,0.61),V(0.75,0.082,0.45),[0.15,0.56,0.99],-0.12);
            part(V(0.,1.129,0.),V(0.115,0.065,0.11),pearl,0.);
            part(V(0.,0.84,0.65),V(0.105,0.105,0.05),pearl,PI/4.);
        }
        9=>for k in [-1.,1.]{
            part(V(k*0.35,0.96,0.01),V(0.185,0.51,0.14),pearl,-k*0.21);
            part(V(k*0.37,1.05,0.145),V(0.095,0.33,0.038),[1.,0.55,0.67],-k*0.21);
        },
        10=>{
            for i in 0..6{
                let t=TAU*i as f64/6.;
                part(V(-0.59+0.20*t.cos(),0.64+0.2*t.sin(),0.53),V(0.155,0.112,0.080),pearl,t);
            }
            part(V(-0.59,0.64,0.62),V(0.132,0.132,0.074),gold,0.);
        }
        _=>{}
    }
}

fn eye_art(mesh:&mut Vec<Face>,eye:usize,x:f64,y:f64,b:f64,spin:Option<f64>){
    let white=[1.,1.,1.];
    let vertex=|u:f64,v:f64|V(x+u,y+v*b,0.822);
    let decal=|mesh:&mut Vec<Face>,points:Vec<V>,rgb:Rgb|{
        mesh.push(Face{points,normal:V(0.,0.,1.),normals:Vec::new(),rgb,shiny:0.});
    };
    if let Some(angle)=spin{
        let at=|i:usize,d:f64|{
            let u=i as f64/44.;let t=angle+u*TAU*1.65;
            let r=0.01+0.188*u+d;
            vertex(t.cos()*r,t.sin()*r*1.22)
        };
        for i in 0..44{
            decal(mesh,vec![at(i,-0.028),at(i,0.028),at(i+1,0.028),at(i+1,-0.028)],white);
        }
        return
    }
    match eye{
        1=>{
            for (dx,dy,r) in [(-0.036,0.069,0.115),(0.06,-0.095,0.047)]{
                decal(mesh,(0..18).map(|k|{
                    let t=TAU*k as f64/18.;vertex(dx+r*t.cos(),dy+r*t.sin())
                }).collect(),white);
            }
        }
        2=>{
            let point=|k:usize|{
                let t=TAU*k as f64/32.;
                vertex(0.155*t.sin().powi(3),0.010*(13.*t.cos()-5.*(2.*t).cos()-2.*(3.*t).cos()-(4.*t).cos()))
            };
            for i in 0..32{decal(mesh,vec![vertex(0.,0.),point(i),point(i+1)],[1.,0.54,0.70]);}
        }
        3=>for s in [-1.,1.]{
            decal(mesh,vec![vertex(-0.14,-s*0.085),vertex(-0.085,-s*0.14),vertex(0.14,s*0.085),vertex(0.085,s*0.14)],white);
        },
        4=>decal(mesh,vec![vertex(0.,0.184),vertex(0.13,0.),vertex(0.,-0.184),vertex(-0.13,0.)],white),
        5=>{
            let point=|i:usize,r:f64|{
                let t=PI*i as f64/16.;vertex(r*t.cos(),r*t.sin()-0.055)
            };
            for i in 0..16{decal(mesh,vec![point(i,0.088),point(i,0.158),point(i+1,0.158),point(i+1,0.088)],white);}
        }
        _=>{
            star(mesh,x-0.025,y+0.073*b,0.822,0.133,b);
            star(mesh,x+0.057,y-0.109*b,0.822,0.047,b);
        }
    }
}

#[path="accelerated.rs"]
mod accelerated;
pub unsafe fn draw(c:P,cx:f64,cy:f64,size:f64,pose:Pose,prefs:crate::settings::Prefs){
    if !accelerated::render(c,cx,cy,size,pose,prefs){
        software(c,cx,cy,size,pose,prefs);
    }
}
fn build_mesh(pose:Pose,prefs:crate::settings::Prefs)->(Vec<Face>,usize){
    let headphones=prefs.accessory==3;
    let mut mesh=Vec::with_capacity(1500);
    let (power,roll)=match prefs.shape{1=>(1.0,0.),2=>(0.43,0.),3=>(0.80,0.),4=>(1.0,0.),_=>(0.49,PI/4.)};
    let rgb=prefs.avatar_color();
    let body=match prefs.shape{3=>V(1.04,0.705,0.72),4=>V(0.88,1.02,0.73),_=>V(0.84,0.89,0.72)};
    ellipsoid(&mut mesh,V(0.,-0.08,0.),body,power,rgb,0.40,32,20,roll);
    if prefs.shape==4 {
        for f in &mut mesh{
            for (v,n) in f.points.iter_mut().zip(f.normals.iter_mut()){
                let taper=1.-0.39*v.1;
                *n=V(n.0/taper,n.1+0.39*v.0*n.0/taper,n.2).unit();
                v.0*=taper;v.1+=0.19*v.1.max(0.).powi(4);
            }
        }
    }
    ornaments(&mut mesh,prefs.accessory);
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
    }
    let first_eye=mesh.len();
    for side in [-1.,1.]{
        let x=side*0.29+pose.look.0*0.064;
        let ey=0.03-pose.look.1*0.063;
        let b=if pose.spiral.is_some(){1.}else{pose.blink.clamp(0.06,1.)};
        ellipsoid(&mut mesh,V(x,ey,0.695),V(0.211,0.332*b,0.118),0.86,[0.075,0.065,0.10],0.07,16,12,0.);
        if b>0.17{
            eye_art(&mut mesh,prefs.eyes,x+pose.look.0*0.045,ey-pose.look.1*0.078*b,b,pose.spiral);
        }
    }
    (mesh,first_eye)
}
pub(super) unsafe fn software(c:P,cx:f64,cy:f64,size:f64,pose:Pose,prefs:crate::settings::Prefs){
    let (mesh,_)=build_mesh(pose,prefs);
    let scale=size*pose.zoom;
    let (sx,sy)=pose.stretch;
    let stretch=sx.hypot(sy);
    let half=(scale*(1.60+stretch*1.7)).ceil() as usize+1;
    let side=half*2;
    let aa=if scale>49.{2}else{3};
    let dim=side*aa;
    let mut buffer=vec![Pixel{z:f64::NEG_INFINITY,rgb:[0.;3]};dim*dim];
    let project=|v:V|{
        let V(x,y,z)=pose.rotate(v);
        let k=scale*aa as f64*5./(5.-z);
        let (mut dx,mut dy)=(x*k,-y*k);
        if stretch>0.0001 {
            let (ux,uy)=(sx/stretch,sy/stretch);
            let along=dx*ux+dy*uy;
            let cross=(dy*ux-dx*uy)/(1.+stretch).sqrt();
            dx=ux*along*(1.+stretch)-uy*cross;
            dy=uy*along*(1.+stretch)+ux*cross;
        }
        V(dim as f64*0.5+dx,dim as f64*0.5+dy,z)
    };
    for f in mesh{
        let n=pose.rotate(f.normal);
        let count=f.points.len();
        let mid=f.points.iter().fold(V(0.,0.,0.),|a,&b|a.add(b)).mul(1./count as f64);
        if n.dot(V(0.,0.,5.).sub(pose.rotate(mid)))<=0.{continue}
        let vertex=|i:usize|{
            let norm=f.normals.get(i).map(|&v|pose.rotate(v)).unwrap_or(n);
            (project(f.points[i]),norm)
        };
        let star=count>4;
        let a=if star{(project(mid),n)}else{vertex(0)};
        for j in (if star{0}else{1})..(if star{count}else{count-1}){
            triangle(&mut buffer,dim,a,vertex(j),vertex((j+1)%count),f.rgb,f.shiny);
        }
    }
    let surface=cairo_image_surface_create(0,side as i32,side as i32);
    if cairo_surface_status(surface)!=0 {cairo_surface_destroy(surface);return}
    cairo_surface_flush(surface);
    let stride=cairo_image_surface_get_stride(surface) as usize;
    let data=cairo_image_surface_get_data(surface);
    for y in 0..side {for x in 0..side {
        let mut sum=[0.0_f64;4];
        for v in 0..aa {for u in 0..aa {
            let px=buffer[(y*aa+v)*dim+x*aa+u];
            if px.z.is_finite(){
                for i in 0..3{sum[i]+=px.rgb[i];}
                sum[3]+=1.;
            }
        }}
        let [r,g,b,a]=sum.map(|v|(v*255./(aa*aa) as f64).round() as u32);
        (data.add(y*stride+x*4) as *mut u32).write((a<<24)|(r<<16)|(g<<8)|b);
    }}
    cairo_surface_mark_dirty(surface);
    cairo_save(c);
    super::rounded(c,cx-half as f64,cy-pose.lift-half as f64,side as f64,side as f64,0.);
    super::cairo_clip(c);
    cairo_set_source_surface(c,surface,cx-half as f64,cy-pose.lift-half as f64);
    cairo_paint(c);cairo_restore(c);cairo_surface_destroy(surface);
}

#[derive(Clone,Copy)]
struct Pixel {z:f64,rgb:Rgb}
fn triangle(buf:&mut [Pixel],dim:usize,(a,na):(V,V),(b,nb):(V,V),(c,nc):(V,V),rgb:Rgb,shine:f64){
    let ab=b.sub(a);let ac=c.sub(a);
    let det=ab.0*ac.1-ab.1*ac.0;
    if det.abs()<1e-8{return}
    let xmin=a.0.min(b.0).min(c.0).floor() as usize;
    let ymin=a.1.min(b.1).min(c.1).floor() as usize;
    let xmax=(a.0.max(b.0).max(c.0).ceil() as usize).min(dim);
    let ymax=(a.1.max(b.1).max(c.1).ceil() as usize).min(dim);
    for y in ymin..ymax{for x in xmin..xmax{
        let dx=x as f64+0.5-a.0;let dy=y as f64+0.5-a.1;
        let u=(dx*ac.1-dy*ac.0)/det;let v=(ab.0*dy-ab.1*dx)/det;
        if u< -1e-7||v< -1e-7||u+v>1.0000001{continue}
        // Interpolate inverse depth for perspective projection.
        let (wa,wb,wc)=((1.-u-v)/(5.-a.2),u/(5.-b.2),v/(5.-c.2));
        let z=5.-1./(wa+wb+wc);
        let px=&mut buf[y*dim+x];
        if z<=px.z{continue}
        let n=na.mul(wa).add(nb.mul(wb)).add(nc.mul(wc)).unit();
        let light=n.dot(V(-0.49,0.59,0.64)).max(0.);
        let highlight=n.dot(V(-0.34,0.42,0.84)).max(0.).powi(24)*shine;
        let rim=(1.-n.2.max(0.)).powi(3)*0.22;
        let mut col=rgb;
        if shine>0. {
            for i in 0..3{
                col[i]=(rgb[i]*(0.54+0.60*light)+highlight+rim*[0.53,0.73,1.][i]).clamp(0.,1.);
            }
        }
        *px=Pixel{z,rgb:col};
    }}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn occlusion(){
        let mut pixels=[Pixel{z:f64::NEG_INFINITY,rgb:[0.;3]};4];
        let normal=V(0.,0.,1.);
        for z in [0.2,0.8,0.1] {
            triangle(&mut pixels,2,(V(0.,0.,z),normal),(V(2.,0.,z),normal),(V(0.,2.,z),normal),[z;3],0.);
        }
        assert_eq!(pixels[0].rgb,[0.8;3]);
        assert!(!pixels[3].z.is_finite());
    }
    #[test]fn rotations_preserve_length(){let p=Pose{yaw:0.76,pitch:1.2,roll:-2.2,..Pose::neutral()};let v=V(1.,2.,3.);assert!((p.rotate(v).dot(p.rotate(v))-14.).abs()<1e-9);}
    #[test]fn all_tricks_finish_neutral(){for v in 0..VARIANTS{let mut p=Pose::neutral();celebration(&mut p,CELEBRATION_LEN,v);let q=p.rotate(V(0.,0.,1.));let n=Pose::neutral().rotate(V(0.,0.,1.));assert!(q.sub(n).dot(q.sub(n))<1e-9);assert!((p.blink-1.).abs()<1e-9);}}
    #[test]fn never_repeat_variant(){let mut s=12345;let mut prev=0;for _ in 0..100{let n=random_next(&mut s,prev);assert!(n<VARIANTS&&n!=prev);prev=n;}}
    #[test]fn reactions_return_to_rest(){for name in ["move","drag","click","double_click","scroll","type","key","screen"]{let r=Reaction::parse(name).unwrap();let mut p=Pose::neutral();r.apply(&mut p,r.duration());assert!((p.yaw-0.13).abs()<1e-9);assert!((p.blink-1.).abs()<1e-9);}}
}
