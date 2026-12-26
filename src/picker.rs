//! Slide-in chooser. Preview tiles are rasterised once per selection page.
use super::*;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Page {Shape, Eyes, Accessory, Palette, MenuColor, Tests}
impl Page {
    fn title(self)->&'static str { match self {
        Self::Shape=>"Форма",Self::Eyes=>"Глаза",Self::Accessory=>"Аксессуары",
        Self::Palette=>"Цвет Пикса",Self::MenuColor=>"Цвет меню",Self::Tests=>"Анимации"
    }}
    fn names(self)->Vec<&'static str>{match self {
        Self::Shape=>settings::SHAPES.to_vec(),Self::Eyes=>settings::EYES.to_vec(),
        Self::Accessory=>settings::ACCESSORY_NAMES.to_vec(),Self::Palette=>settings::PALETTE_NAMES.to_vec(),
        Self::MenuColor=>settings::MENU_COLORS.to_vec(),
        Self::Tests=>settings::TESTS.iter().map(|t|t.1).chain(["Перенос","Капля","Пружина"]).collect(),
    }}
    pub(super) fn set(self,p:&mut Prefs,index:usize){
        if index>=self.names().len(){return}
        match self {
            Self::Shape=>p.shape=index,Self::Eyes=>p.eyes=index,Self::Accessory=>p.accessory=index,
            Self::Palette=>p.palette=index,Self::MenuColor=>p.menu_color=index,Self::Tests=>{}
        }
    }
    fn height(self)->f64{match self{Self::Shape|Self::Eyes|Self::Palette=>100.,Self::MenuColor=>82.,_=>59.}}
    pub(super) fn hit(self,x:f64,y:f64)->Option<usize>{
        if !(121.0..329.).contains(&x)||!(47.0..402.).contains(&y){return None}
        let (x,y)=(x-121.,y-47.);
        if x%106.>=100.||y%self.height()>=self.height()-5.{return None}
        let i=(y/self.height()) as usize*2+(x/106.) as usize;
        (i<self.names().len()).then_some(i)
    }
}
#[link(name="cairo")]
extern "C"{
    fn cairo_image_surface_create(f:i32,w:i32,h:i32)->P;
    fn cairo_create(surface:P)->P;
    fn cairo_surface_status(surface:P)->i32;
    fn cairo_paint_with_alpha(cr:P,alpha:f64);
    fn cairo_destroy(cr:P);
    fn cairo_surface_destroy(surface:P);
    fn cairo_set_source_surface(cr:P,surface:P,x:f64,y:f64);
}
pub(super) struct Drawer {
    pub page:Page,pub progress:f64,pub closing:bool,
    cache:std::cell::Cell<P>,key:std::cell::Cell<Option<Prefs>>
}
impl Drop for Drawer {
    fn drop(&mut self){let s=self.cache.get();if !s.is_null(){unsafe{cairo_surface_destroy(s);}}}
}
impl Drawer {
    pub fn new(page:Page)->Self{Self{page,progress:0.,closing:false,cache:std::cell::Cell::new(ptr::null_mut()),key:std::cell::Cell::new(None)}}
    pub fn advance(&mut self,delta:f64)->bool{
        self.progress=(self.progress+if self.closing{-delta}else{delta}).clamp(0.,1.);
        self.closing&&self.progress<=0.
    }
    pub unsafe fn draw(&self,c:P,left:f64,top:f64,p:Prefs,progress:f64){
        let e=settings::smooth(progress);
        if e<0.001{return}
        if self.key.get()!=Some(p){
            let surface=cairo_image_surface_create(0,231,MENU_H);
            let cr=cairo_create(surface);
            self.paint(cr,p);
            cairo_destroy(cr);
            let old=self.cache.replace(surface);
            if !old.is_null(){cairo_surface_destroy(old);}
            self.key.set(Some(p));
        }
        cairo_save(c);
        cairo_translate(c,left+113.+231.*(1.-e),top);
        rounded(c,0.,0.,231.,MENU_H as f64,0.);cairo_clip(c);
        cairo_set_source_surface(c,self.cache.get(),0.,0.);cairo_paint(c);cairo_restore(c);
    }
    unsafe fn paint(&self,c:P,p:Prefs){
        color(c,tint(p,0.032,0.070,1.));cairo_paint(c);
        label(c,"‹",23.,10.,5.,1.);
        label(c,self.page.title(),15.,34.,13.,1.);
        dot(c,204.,22.,11.,[1.,1.,1.,0.09]);
        label(c,"×",16.,197.,10.,0.88);
        for (i,name) in self.page.names().into_iter().enumerate(){
            let mut candidate=p;
            self.page.set(&mut candidate,i);
            let selected=candidate==p && self.page!=Page::Tests;
            let x=8.+(i%2) as f64*106.;
            let y=47.+(i/2) as f64*self.page.height();
            let h=self.page.height()-5.;
            rounded(c,x,y,100.,h,13.);
            color(c,if selected{tint(p,0.09,0.34,1.)}else{[1.,1.,1.,0.061]});cairo_fill(c);
            if selected{
                rounded(c,x+0.6,y+0.6,98.8,h-1.2,12.4);
                color(c,tint(p,0.35,0.65,1.));cairo_set_line_width(c,1.3);cairo_stroke(c);
                dot(c,x+89.,y+10.,3.,[1.,1.,1.,1.]);
            }
            if self.page==Page::Tests{
                center(c,name,x+50.,y+h*0.5,11.);
            }else{
                let cy=y+(h-16.)*0.5+1.;
                if self.page==Page::MenuColor || self.page==Page::Palette {
                    let col=if self.page==Page::Palette{candidate.avatar_color()}else{candidate.tint()};
                    dot(c,x+50.,cy,16.,[col[0],col[1],col[2],1.]);
                    if name=="Обои"{center(c,"◈",x+50.,cy,14.);}
                }else{
                    let mut pose=Pose::neutral();pose.yaw=0.;pose.pitch=0.;pose.roll=0.;
                    if self.page==Page::Eyes{candidate.accessory=0;}
                    model::software(c,x+50.,cy,if h<60.{13.4}else{25.},pose,candidate);
                }
                center(c,name,x+50.,y+h-11.,11.);
            }
        }
    }
}
unsafe fn center(c:P,text:&str,x:f64,y:f64,size:f64){
    let l=layout(c,text,size,None,None);let(w,h)=measure(l);
    show(c,l,x-w as f64*0.5,y-h as f64*0.5,1.);g_object_unref(l);
}
// Cache the dense, static part of the panel at 1:1. The moving avatar,
// text entry, microphone and notification state never enter this surface.
#[derive(Default)]
pub(super) struct Controls(std::cell::Cell<Option<(Prefs,P)>>);
impl Drop for Controls {
    fn drop(&mut self){
        if let Some((_,s))=self.0.take(){unsafe{cairo_surface_destroy(s);}}
    }
}
impl Controls {
    pub unsafe fn paint(&self,c:P,left:f64,top:f64,p:Prefs,a:f64){
        if self.0.get().map(|(key,_)|key)!=Some(p){
            let surface=cairo_image_surface_create(0,231,MENU_H-130);
            if cairo_surface_status(surface)!=0{
                cairo_surface_destroy(surface);
                controls(c,left,top,p,a);return
            }
            let cr=cairo_create(surface);
            controls(cr,-113.,-130.,p,1.);
            cairo_destroy(cr);
            if let Some((_,old))=self.0.replace(Some((p,surface))){cairo_surface_destroy(old);}
        }
        if let Some((_,image))=self.0.get(){
            cairo_save(c);
            cairo_set_source_surface(c,image,left+113.,top+130.);
            cairo_paint_with_alpha(c,a);
            cairo_restore(c);
        }
    }
}
unsafe fn controls(c:P,left:f64,top:f64,p:Prefs,a:f64){
    for (row,title,index) in [(0,"Движения Пикса",p.speed_index),(1,"Открытие меню",p.ui_index)]{
        let y=top+138.+43.*row as f64;
        label(c,title,12.,left+123.,y,0.9*a);
        label(c,settings::SPEED_LABELS[index],11.,left+289.,y,a);
        let x=left+132.;let ty=y+28.;
        rounded(c,x,ty-2.,180.,4.,2.);color(c,[1.,1.,1.,0.13*a]);cairo_fill(c);
        if index>0{rounded(c,x,ty-2.,45.*index as f64,4.,2.);color(c,tint(p,0.15,0.84,a));cairo_fill(c);}
        for i in 0..5{
            let tx=x+45.*i as f64;
            dot(c,tx,ty,if i==index{6.5}else{2.6},if i==index{[1.,1.,1.,a]}else{tint(p,0.33,0.35,a)});
        }
    }
    rounded(c,left+121.,top+230.,205.,136.,14.);color(c,[1.,1.,1.,0.064*a]);cairo_fill(c);
    for (i,(title,name)) in [
        ("Форма",settings::SHAPES[p.shape]),("Глаза",settings::EYES[p.eyes]),
        ("Аксессуар",settings::ACCESSORY_NAMES[p.accessory]),("Цвет",settings::PALETTE_NAMES[p.palette])
    ].into_iter().enumerate(){
        let y=top+230.+34.*i as f64;
        if i>0{rounded(c,left+133.,y,179.,1.,0.5);color(c,[1.,1.,1.,0.08*a]);cairo_fill(c);}
        label(c,title,12.,left+132.,y+9.,0.82*a);
        let line=layout(c,name,11.,Some(99),Some(18));
        let (vw,_)=measure(line);show(c,line,left+300.-vw as f64,y+10.,a);g_object_unref(line);
        label(c,"›",16.,left+308.,y+6.,0.65*a);
    }
    for (x,w,title) in [(121.,131.,"Анимации"),(259.,67.,"Капля")]{
        rounded(c,left+x,top+375.,w,30.,14.);color(c,tint(p,0.089,0.30,a));cairo_fill(c);
        let l=layout(c,title,12.,None,None);
        let (tw,th)=measure(l);
        show(c,l,left+x+(w-tw as f64)*0.5,top+390.-th as f64*0.5,a);
        g_object_unref(l);
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn render_catalog_offscreen(){
        // Validate every tile without a Wayland display or real input.
        unsafe {
            let surface=cairo_image_surface_create(0,MENU_W,MENU_H);
            let cr=cairo_create(surface);
            let cache=Controls::default();
            for p in [Prefs::default(),Prefs::default(),Prefs{palette:2,..Prefs::default()}]{
                cache.paint(cr,0.,0.,p,0.5);
                assert_eq!(cache.0.get().unwrap().0,p);
            }
            for page in [Page::Shape,Page::Eyes,Page::Accessory,Page::MenuColor,Page::Palette,Page::Tests]{
                let mut d=Drawer::new(page);
                d.advance(1.);
                d.draw(cr,0.,0.,Prefs::default(),d.progress);
                assert!(!d.cache.get().is_null());
                d.closing=true;
                assert!(d.advance(1.));
            }
            cairo_destroy(cr);cairo_surface_destroy(surface);
        }
    }
    #[test]fn all_reachable(){
        for page in [Page::Shape,Page::Eyes,Page::Accessory,Page::MenuColor,Page::Palette,Page::Tests]{
            for i in 0..page.names().len(){
                let x=171.+(i%2) as f64*106.;let y=47.+(i/2) as f64*page.height()+24.;
                assert_eq!(page.hit(x,y),Some(i));
            }
            assert_eq!(page.hit(224.,80.),None);
        }
    }
}
