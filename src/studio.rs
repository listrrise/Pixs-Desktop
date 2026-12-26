//! Expanded desktop settings. Drawing lives on the click-through layer.
//! The menu input surface stays stationary during the implicit Wayland grab.
use super::*;
type Rect = (i32,i32,i32,i32);
const BASE:f64=864.;
#[derive(Clone,Copy)]
enum Drag {
    Spin(f64,f64,f64,f64),
    Move(f64,f64),
    Resize(f64,f64),
    Position(u16,u16),
    Volume(u8),
}
pub(super) struct Studio {
    pub open:bool,
    pub rect:Rect,
    pub applied:Option<Rect>,
    preview:Option<Rect>,
    drag:Option<Drag>,
    yaw:f64,
    pitch:f64,
    tab:usize,
}
fn fit(width:i32,w:i32,h:i32)->i32{
    let max=1200.min(w-24).min((h-24)*3/2);
    width.clamp(690.min(max),max)/3*3
}
fn center(width:i32,w:i32,h:i32)->Rect{
    let a=fit(width,w,h);let b=a*2/3;
    ((w-a)/2,(h-b)/2,a,b)
}
fn translate((x,y,a,b):Rect,dx:i32,dy:i32,w:i32,h:i32)->Rect{
    ((x+dx).clamp(8,w-a-8),(y+dy).clamp(8,h-b-8),a,b)
}
fn resize((x,y,a,_):Rect,dx:f64,dy:f64,w:i32,h:i32)->Rect{
    // Project the pointer delta onto the fixed-aspect diagonal.
    let width=a+((9.*dx+6.*dy)/13.).round() as i32;
    let a=fit(width,w-x+16,h-y+16);
    (x,y,a,a*2/3)
}
impl Studio{
    pub fn new()->Self{
        Self{open:false,rect:(0,0,864,576),applied:None,preview:None,drag:None,yaw:0.,pitch:0.,tab:0}
    }
    pub fn view(&self)->Rect{self.preview.unwrap_or(self.rect)}
    pub fn expand(&mut self){
        let(w,h)=expected_size();
        self.rect=center(self.rect.2,w,h);
        self.open=true;self.drag=None;self.preview=None;
    }
    pub fn close(&mut self){self.open=false;self.drag=None;self.preview=None;}
    pub fn dragging(&self)->bool{self.drag.is_some()}
    pub fn angles(&self)->(f64,f64){(self.yaw,self.pitch)}
    pub fn spin(&mut self,x:f64,y:f64,b:u32){
        if b==1{self.drag=Some(Drag::Spin(x,y,self.yaw,self.pitch));}
        if b==3{self.yaw=0.;self.pitch=0.;self.drag=None;}
    }
    fn point(&self,x:f64,y:f64)->(f64,f64){
        let s=BASE/self.rect.2 as f64;(x*s,y*s)
    }
    pub fn volume(&mut self,x:f64,y:f64,p:&mut Prefs){
        self.drag=Some(Drag::Volume(p.volume));self.update(x,y,p);
    }
    fn update(&mut self,x:f64,y:f64,p:&mut Prefs){
        match self.drag{
            Some(Drag::Spin(sx,sy,a,b))=>{
                let k=if self.open{0.013*BASE/self.rect.2 as f64}else{0.032};
                self.yaw=(a+(x-sx)*k)%std::f64::consts::TAU;
                self.pitch=(b+(y-sy)*k).clamp(-1.32,1.42);
            }
            Some(Drag::Move(sx,sy))=>{
                let(w,h)=expected_size();
                self.preview=Some(translate(self.rect,(x-sx).round() as i32,(y-sy).round() as i32,w,h));
            }
            Some(Drag::Resize(sx,sy))=>{
                let(w,h)=expected_size();
                self.preview=Some(resize(self.rect,x-sx,y-sy,w,h));
            }
            Some(Drag::Volume(_))=>{
                let f=if self.open{(self.point(x,y).0-555.)/266.}else{(x-23.)/74.};
                p.volume=(f.clamp(0.,1.)*100.).round() as u8;
            }
            Some(Drag::Position(..))=>{
                let (x,y)=self.point(x,y);
                p.pos_x=((x-413.)/368.*1000.).round().clamp(0.,1000.) as u16;
                p.pos_y=((y-286.)/207.*1000.).round().clamp(0.,1000.) as u16;
            }
            None=>{}
        }
    }
}
pub(super) extern "C" fn motion(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    if !st.studio.dragging(){return 0}
    let(mut x,mut y)=(0.,0.);
    if gdk_event_get_coords(event,&mut x,&mut y)!=0{
        st.studio.update(x,y,&mut st.prefs);
        if st.studio.open{gtk_widget_queue_draw(st.window);} // Compact spin uses the frame clock.
    }
    1
}}
pub(super) extern "C" fn release(_:P,event:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);let mut b=0;
    if !st.studio.dragging()||gdk_event_get_button(event,&mut b)==0||b!=1{return 0}
    let(mut x,mut y)=(0.,0.);
    if gdk_event_get_coords(event,&mut x,&mut y)!=0{st.studio.update(x,y,&mut st.prefs);}
    if let Some(rect)=st.studio.preview.take(){st.studio.rect=rect;}
    match st.studio.drag.take(){
        Some(Drag::Volume(_))=>{st.save_prefs();sfx::emit(Cue::Tap,st.prefs.volume);}
        Some(Drag::Position(..))=>st.save_prefs(),
        _=>{}
    }
    gtk_widget_queue_draw(st.window);gtk_widget_queue_draw(st.menu_window);1
}}
pub(super) extern "C" fn broken(_:P,_:P,data:P)->B{unsafe{
    let st=&mut *(data as *mut State);
    match st.studio.drag.take(){
        Some(Drag::Volume(v))=>st.prefs.volume=v,
        Some(Drag::Position(x,y))=>{st.prefs.pos_x=x;st.prefs.pos_y=y;}
        _=>{}
    }
    st.studio.preview=None;gtk_widget_queue_draw(st.window);0
}}

#[derive(Clone,Copy,Debug,PartialEq)]
enum Action{Tab,Shape,Eye,Accessory,Palette,Menu,Speed,Ui,Size,Follow,Notify,Reset,Collapse,Close,Center}
#[derive(Clone,Copy)]
struct Control{kind:Action,i:usize,x:f64,y:f64,w:f64,h:f64,name:&'static str,selected:bool}
impl Control{
    fn contains(self,x:f64,y:f64)->bool{
        x>=self.x && y>=self.y && x<self.x+self.w && y<self.y+self.h
    }
}
fn controls(p:Prefs,tab:usize)->Vec<Control>{
    use Action::*;
    let mut list=Vec::new();
    let mut grid=|kind:Action,names:&[&'static str],active:usize,cols:usize,y:f64,h:f64|{
        let step=482./cols as f64;
        for (i,&name) in names.iter().enumerate(){
            list.push(Control{kind,i,x:359.+step*(i%cols) as f64,y:y+(i/cols) as f64*(h+6.),
                w:step-6.,h,name,selected:active==i});
        }
    };
    grid(Tab,&["Внешность","Движение","Виджет","Цвета"],tab,4,82.,39.);
    match tab{
        0=>{
            grid(Shape,&settings::SHAPES,p.shape,5,170.,34.);
            grid(Eye,&settings::EYES,p.eyes,6,241.,34.);
            grid(Accessory,&settings::ACCESSORY_NAMES,p.accessory,4,312.,32.);
            grid(Palette,&settings::PALETTE_NAMES,p.palette,6,454.,48.);
        }
        1=>{
            grid(Speed,&settings::SPEED_LABELS,p.speed_index,5,182.,40.);
            grid(Ui,&settings::SPEED_LABELS,p.ui_index,5,276.,40.);
            if std::env::var("PIXS_BACKEND").as_deref()!=Ok("portal"){grid(Follow,&["Следить за курсором"],if p.follow_cursor{0}else{1},1,350.,62.);}
            grid(Notify,&["Автоуведомления"],if p.auto_notify{0}else{1},1,424.,62.);
        }
        2=>{
            grid(Size,&["34 px","42 px","50 px","60 px","72 px"],p.size_index,5,175.,37.);
        }
        _=>{grid(Palette,&settings::PALETTE_NAMES,p.palette,3,181.,60.);grid(Menu,&settings::MENU_COLORS,p.menu_color,4,375.,47.);}
    }
    for (kind,name,x,y,w,h) in [
        (Reset,"Сбросить ракурс",84.,482.,192.,38.),
        (Center,"По центру",613.,20.,104.,33.),
        (Collapse,"Свернуть",725.,20.,86.,33.),
        (Close,"×",817.,20.,33.,33.)
    ]{list.push(Control{kind,i:0,x,y,w,h,name,selected:false});}
    list
}
pub(super) unsafe fn press(st:&mut State,px:f64,py:f64,b:u32)->B{
    use Action::*;
    let (x,y)=st.studio.point(px,py);
    if (22.0..338.).contains(&x)&&(110.0..433.).contains(&y){
        st.studio.spin(px,py,b);return 1
    }
    if b!=1{return 1}
    if st.studio.tab==1 && (543.0..834.).contains(&x) && (496.0..536.).contains(&y){
        st.studio.volume(px,py,&mut st.prefs);gtk_widget_queue_draw(st.window);return 1
    }
    if x>=828.&&y>=540.{st.studio.drag=Some(Drag::Resize(px,py));return 1}
    if let Some(ctrl)=controls(st.prefs,st.studio.tab).into_iter().find(|q|q.contains(x,y)){
        let i=ctrl.i;
        let old=st.prefs;
        match ctrl.kind{
            Close=>{sfx::emit(Cue::Close,st.prefs.volume);st.studio.close();st.menu_open=false;st.menu_progress=0.;hide(st.menu_window);}
            Collapse=>{st.studio.close();hide(st.menu_window);}
            Center=>st.studio.expand(),
            Reset=>st.studio.spin(0.,0.,3),
            Tab=>st.studio.tab=i,
            Shape=>st.prefs.shape=i,Eye=>st.prefs.eyes=i,Accessory=>st.prefs.accessory=i,
            Palette=>st.prefs.palette=i,Menu=>st.prefs.menu_color=i,
            Speed=>st.prefs.speed_index=i,Ui=>st.prefs.ui_index=i,
            Follow=>st.prefs.follow_cursor=!st.prefs.follow_cursor,
            Notify=>st.prefs.auto_notify=!st.prefs.auto_notify,
            Size=>{st.prefs.size_index=i;st.width=st.prefs.size() as f64;st.width_target=st.width;st.velocity=0.;}
        }
        if old!=st.prefs{st.save_prefs();}
    }else if y<70.{
        st.studio.drag=Some(Drag::Move(px,py));
    }else if st.studio.tab==2&&(398.0..796.).contains(&x)&&(271.0..508.).contains(&y){
        st.studio.drag=Some(Drag::Position(st.prefs.pos_x,st.prefs.pos_y));
        st.studio.update(px,py,&mut st.prefs);
    }
    gtk_widget_queue_draw(st.window);gtk_widget_queue_draw(st.menu_window);1
}

unsafe fn tile(c:P,x:f64,y:f64,w:f64,h:f64,r:f64,rgba:[f64;4]){
    rounded(c,x,y,w,h,r);color(c,rgba);cairo_fill(c);
}
unsafe fn mid(c:P,s:&str,size:f64,x:f64,y:f64,alpha:f64){
    let l=layout(c,s,size,None,None);let(w,h)=measure(l);
    show(c,l,x-w as f64/2.,y-h as f64/2.,alpha);g_object_unref(l);
}
pub(super) unsafe fn expand_icon(c:P,x:f64,y:f64,a:f64){
    dot(c,x,y,11.,[1.,1.,1.,0.10*a]);color(c,[0.95,0.94,1.,a]);cairo_set_line_width(c,1.4);
    for s in [-1.,1.]{
        cairo_move_to(c,x+s*0.5,y-s*4.5);cairo_line_to(c,x+s*4.5,y-s*4.5);
        cairo_line_to(c,x+s*4.5,y-s*0.5);cairo_move_to(c,x,y);cairo_line_to(c,x+s*4.5,y-s*4.5);
    }
    cairo_stroke(c);
}
unsafe fn render_control(c:P,q:Control,p:Prefs){
    use Action::*;
    let Control{kind,i,x,y,w,h,name,selected}=q;
    let (cx,cy)=(x+w/2.,y+h/2.);
    let switch=matches!(kind,Follow|Notify);
    let active=selected&&!switch;
    let bg=if active{tint(p,0.10,0.45,0.98)}else{[1.,1.,1.,0.062]};
    tile(c,x,y,w,h,if kind==Close{17.}else{10.},bg);
    if active{
        rounded(c,x+0.5,y+0.5,w-1.,h-1.,10.);
        color(c,tint(p,0.52,0.46,0.85));cairo_set_line_width(c,1.15);cairo_stroke(c);
    }
    if switch{
        label(c,name,15.,x+17.,y+20.,0.96);
        toggle(c,x+w-54.,cy-10.,selected,1.,p);
    }else if matches!(kind,Palette|Menu){
        let col=if kind==Palette{Prefs{palette:i,..p}.avatar_color()}else{Prefs{menu_color:i,..p}.tint()};
        dot(c,cx,cy-8.,7.5,[col[0],col[1],col[2],1.]);
        mid(c,name,if w<80.{10.}else{12.},cx,cy+10.,0.95);
    }else{
        let size=match kind{Tab=>14.,Close=>23.,Eye=>11.5,_=>12.5};
        mid(c,name,size,cx,cy,if active{1.}else{0.87});
    }
}
pub(super) unsafe fn paint(c:P,st:&State,f:motion::Frame){
    let p=st.prefs;let s=&st.studio;let scale=f.view.2/BASE;
    cairo_save(c);cairo_scale(c,scale,scale);
    panel(c,0.,0.,864.,576.,23.,p);
    rounded(c,0.,0.,864.,576.,23.);cairo_clip(c);
    // Title bar and six-dot drag handle.
    for i in 0..3{for j in 0..2{
        dot(c,27.+7.*j as f64,30.+i as f64*7.,1.5,[1.,1.,1.,0.48]);
    }}
    label(c,"Пикс",23.,51.,21.,1.);
    label(c,"/   Настройки",15.,125.,27.,0.62);
    tile(c,22.,82.,316.,463.,19.,tint(p,0.075,0.15,0.93));
    cairo_save(c);rounded(c,22.,82.,316.,463.,19.);cairo_clip(c);
    for (r,alpha) in [(186.,0.07),(139.,0.09),(106.,0.11)]{
        dot(c,180.,265.,r,tint(p,0.21,0.75,alpha));
    }
    for (x,y,r) in [(60.,157.,3.),(289.,355.,4.),(276.,150.,5.),(94.,376.,2.),(55.,309.,1.5),(239.,124.,1.6)]{
        color(c,[1.,1.,1.,0.71]);cairo_set_line_width(c,1.45);
        cairo_move_to(c,x-r,y);cairo_line_to(c,x+r,y);cairo_move_to(c,x,y-r);cairo_line_to(c,x,y+r);cairo_stroke(c);
    }
    let pose=f.pose(st);
    model::draw(c,180.,267.,92.,pose,p);
    cairo_restore(c);
    mid(c,"Зажми ЛКМ и вращай Пикса",14.,180.,437.,0.93);
    mid(c,"ПКМ вернёт исходный ракурс",12.,180.,459.,0.65);
    let titles:&[(&str,f64)]=match s.tab{
        0=>&[("Форма",144.),("Глаза",215.),("Аксессуар",286.),("Цвет Пикса",428.)],
        1=>&[("Скорость Пикса",150.),("Открытие меню и капля",244.)],
        2=>&[("Размер виджета",144.),("Перетащи точку на миниатюре экрана",237.)],
        _=>&[("Цвет Пикса",149.),("Цвет меню",343.)]
    };
    for &(title,y) in titles{label(c,title,14.,360.,y,0.92);}
    if s.tab==1{
        label(c,&format!("Звуки Пикса   {}%",p.volume),14.,360.,506.,0.92);
        volume_track(c,p,555.,516.,266.,1.);
    }
    if s.tab==2{
        tile(c,398.,271.,398.,237.,14.,[0.,0.,0.,0.29]);
        rounded(c,398.,271.,398.,237.,14.);color(c,tint(p,0.48,0.38,0.50));cairo_set_line_width(c,1.);cairo_stroke(c);
        for i in 1..3{
            let x=413.+368.*i as f64/3.;let y=286.+69.*i as f64;
            cairo_move_to(c,x,286.);cairo_line_to(c,x,493.);
            cairo_move_to(c,413.,y);cairo_line_to(c,781.,y);
        }
        color(c,[1.,1.,1.,0.085]);cairo_stroke(c);
        let x=413.+368.*p.pos_x as f64/1000.;let y=286.+207.*p.pos_y as f64/1000.;
        let r=p.size() as f64*0.15;
        dot(c,x,y,r+2.,[1.,1.,1.,0.9]);dot(c,x,y,r,tint(p,0.08,0.90,1.));
        let(w,h)=expected_size();let(x,y,_,_)=settings::placement(p,w,h);
        mid(c,&format!("X  {}     Y  {}",x,y),12.,597.,525.,0.7);
    }
    for q in controls(p,s.tab){render_control(c,q,p);}
    if st.save_failed{label(c,"Не удалось сохранить настройки",12.,359.,546.,1.);}
    if st.voice.listening{motion::mic(c,60.,267.,f.level,1.);label(c,"Микрофон включён",12.,254.,29.,0.83);}
    for n in [8.,14.,20.]{
        cairo_move_to(c,850.-n,562.);cairo_line_to(c,850.,562.-n);
    }
    color(c,[1.,1.,1.,0.60]);cairo_set_line_width(c,1.7);cairo_stroke(c);
    cairo_restore(c);
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn volume_track_hits(){
        let mut s=Studio::new();let mut p=Prefs::default();
        for (x,v) in [(23.,0),(60.,50),(97.,100),(105.,100)]{
            s.volume(x,102.,&mut p);assert_eq!(p.volume,v);
        }
        s.open=true;s.rect=(0,0,864,576);s.volume(688.,516.,&mut p);assert_eq!(p.volume,50);
    }
    #[test]fn centered_and_on_screen(){
        assert_eq!(center(864,1920,1080),(528,252,864,576));
        for (w,h) in [(480,480),(1280,720),(1920,1080),(3840,2160)]{
            for width in [400,690,864,1200,3000]{
                let base=center(width,w,h);
                for dx in [-8000,0,8000]{for dy in [-8000,0,8000]{
                    let moved=translate(base,dx,dy,w,h);
                    for (x,y,a,b) in [moved,resize(moved,-3000.,-2000.,w,h),resize(moved,3000.,2000.,w,h)]{
                        assert!(x>=8 && y>=8 && x+a<=w-8 && y+b<=h-8);
                        assert_eq!(a*2,b*3);
                    }
                }}
            }
        }
    }
    #[test]fn control_layout_and_scaled_hits(){
        let mut s=Studio::new();
        for width in [690,864,1200]{
            s.rect=center(width,1920,1080);
            let scale=width as f64/BASE;
            for tab in 0..4{
                let items=controls(Prefs::default(),tab);
                for q in &items{
                    assert!(q.x>=0. && q.y>=0. && q.x+q.w<=BASE && q.y+q.h<=576.);
                    let (x,y)=s.point((q.x+q.w*0.5)*scale,(q.y+q.h*0.5)*scale);
                    assert!(q.contains(x,y));
                    assert_eq!(items.iter().filter(|v|v.contains(x,y)).count(),1);
                }
            }
        }
    }
    #[test]fn spin_does_not_move_widget(){
        let mut s=Studio::new();let mut p=Prefs::default();
        for expanded in [false,true]{
            s.open=expanded;s.spin(40.,40.,1);s.update(107.,1000.,&mut p);
            assert!(s.yaw>0. && s.pitch<=1.42);assert_eq!(p,Prefs::default());
            s.spin(0.,0.,3);assert_eq!((s.yaw,s.pitch),(0.,0.));
        }
    }
    #[test]fn placement_clamps_to_monitor(){
        let mut s=Studio::new();let mut p=Prefs::default();
        s.drag=Some(Drag::Position(0,0));
        s.update(-5.,900.,&mut p);assert_eq!((p.pos_x,p.pos_y),(0,1000));
        s.update(900.,0.,&mut p);assert_eq!((p.pos_x,p.pos_y),(1000,0));
    }
}
