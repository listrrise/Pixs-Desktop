//! Local-only preferences and geometry for the small settings panel.
use std::{fs,io::{self,Write},path::PathBuf,os::unix::fs::OpenOptionsExt};
pub const MENU_W:i32=344;
pub const MENU_H:i32=420;
pub const MARGIN_RIGHT:i32=14;
pub const MARGIN_TOP:i32=12;
pub const SIZES:[i32;5]=[34,42,50,60,72];
pub const PALETTES:[[f64;3];5]=[[0.60,0.28,0.96],[0.18,0.65,0.95],[0.95,0.30,0.57],[0.14,0.80,0.55],[0.99,0.67,0.21]];
pub const PALETTE_NAMES:[&str;6]=["Фиолетовый","Голубой","Розовый","Мятный","Янтарный","Обои"];
pub const ACCESSORY_NAMES:[&str;11]=["Нет","Ушки","Антенна","Наушники","Корона","Бант","Росток","Нимб","Кепка","Заяц","Цветок"];
pub const SHAPES:[&str;5]=["Ромб","Сфера","Куб","Капсула","Капля"];
pub const EYES:[&str;6]=["Звёзды","Искры","Сердца","Крестики","Ромбы","Дуги"];
pub const MENU_COLORS:[&str;8]=["Как Пикс","Графит","Фиолетовый","Голубой","Розовый","Мятный","Янтарный","Обои"];
pub const SPEEDS:[f64;5]=[0.5,0.65,0.8,1.0,1.25];
pub const TESTS:[(&str,&str);9]=[
    ("click","Клик"),("double_click","2 клика"),("move","Курсор"),
    ("type","Печать"),("scroll","Скролл"),("key","Клавиша"),
    ("screen","Экран"),("success","Готово"),("error","Ошибка"),
];
pub const SPEED_LABELS:[&str;5]=["0,5×","0,65×","0,8×","1×","1,25×"];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Prefs {pub volume:u8,pub voice_input:bool,pub auto_notify:bool,pub follow_cursor:bool,pub speed_index:usize,pub ui_index:usize,pub eyes:usize,pub shape:usize,pub palette:usize,pub accessory:usize,pub size_index:usize,pub pos_x:u16,pub pos_y:u16,pub menu_color:usize,pub wallpaper:Option<[u8;3]>}
impl Default for Prefs {fn default()->Self{Self{volume:35,voice_input:false,auto_notify:true,follow_cursor:false,speed_index:1,ui_index:3,eyes:0,shape:0,palette:0,accessory:3,size_index:0,pos_x:1000,pos_y:0,menu_color:0,wallpaper:None}}}
impl Prefs {
    pub fn ui_speed(self)->f64{SPEEDS[self.ui_index]}
    pub fn speed(self)->f64{SPEEDS[self.speed_index.min(SPEEDS.len()-1)]}
    pub fn size(self)->i32{SIZES[self.size_index]}
    pub fn wallpaper_color(self)->[f64;3]{self.wallpaper.map(|a|a.map(|v|v as f64/255.)).unwrap_or(PALETTES[0])}
    pub fn avatar_color(self)->[f64;3]{PALETTES.get(self.palette).copied().unwrap_or_else(||self.wallpaper_color())}
    pub fn needs_wallpaper(self)->bool{self.palette==5||self.menu_color==7}
    pub fn tint(self)->[f64;3]{match self.menu_color{0=>self.avatar_color(),1=>[0.48,0.49,0.54],7=>self.wallpaper_color(),n=>PALETTES[n-2]}}
    pub fn parse(text:&str)->Self{
        let mut out=Self::default();
        let mut legacy=None;
        let mut accessory=None;
        for line in text.lines(){
            if let Some((key,value))=line.split_once('='){
                match (key,value){
                    ("headphones","true")=>legacy=Some(true),("headphones","false")=>legacy=Some(false),
                    ("voice_input","true")=>out.voice_input=true,("voice_input","false")=>out.voice_input=false,
                    ("auto_notify","true")=>out.auto_notify=true,("auto_notify","false")=>out.auto_notify=false,
                    ("follow_cursor","true")=>out.follow_cursor=true,("follow_cursor","false")=>out.follow_cursor=false,
                    ("eyes",v)=>if let Ok(n)=v.parse::<usize>(){if n<EYES.len(){out.eyes=n}},
                    ("ui_speed",v)=>if let Ok(n)=v.parse::<usize>(){if n<SPEEDS.len(){out.ui_index=n}},
                    ("volume",v)=>if let Ok(n)=v.parse::<u8>(){if n<=100{out.volume=n}},
                    ("speed",v)=>if let Ok(n)=v.parse::<usize>(){if n<SPEEDS.len(){out.speed_index=n}},
                    ("shape",v)=>if let Ok(n)=v.parse::<usize>(){if n<SHAPES.len(){out.shape=n}},
                    ("palette",v)=>if let Ok(n)=v.parse::<usize>(){if n<PALETTE_NAMES.len(){out.palette=n}},
                    ("accessory",v)=>if let Ok(n)=v.parse::<usize>(){if n<ACCESSORY_NAMES.len(){accessory=Some(n)}},
                    ("size",v)=>if let Ok(n)=v.parse::<usize>(){if n<SIZES.len(){out.size_index=n}},
                    ("pos_x",v)=>if let Ok(n)=v.parse::<u16>(){if n<=1000{out.pos_x=n}},
                    ("pos_y",v)=>if let Ok(n)=v.parse::<u16>(){if n<=1000{out.pos_y=n}},
                    ("menu_color",v)=>if let Ok(n)=v.parse::<usize>(){if n<MENU_COLORS.len(){out.menu_color=n}},
                    _=>{}
                }
            }
        }
        out.accessory=match(accessory,legacy){(Some(0),Some(true))|(None,Some(true))=>3,(None,Some(false))=>0,(Some(n),_)=>n,_=>3};
        out
    }
    fn serialize(self)->String{format!("volume={}\nvoice_input={}\nauto_notify={}\nfollow_cursor={}\nspeed={}\nui_speed={}\neyes={}\nshape={}\npalette={}\naccessory={}\nsize={}\npos_x={}\npos_y={}\nmenu_color={}\n",self.volume,self.voice_input,self.auto_notify,self.follow_cursor,self.speed_index,self.ui_index,self.eyes,self.shape,self.palette,self.accessory,self.size_index,self.pos_x,self.pos_y,self.menu_color)}
    fn path()->Option<PathBuf>{
        let root=std::env::var_os("XDG_CONFIG_HOME").filter(|p|!p.is_empty()).map(PathBuf::from)
            .filter(|p|p.is_absolute()).or_else(||std::env::var_os("HOME").map(|p|PathBuf::from(p).join(".config")))?;
        Some(root.join("pixs-desktop/preferences.conf"))
    }
    pub fn load()->Self{Self::path().and_then(|p|fs::read_to_string(p).ok()).filter(|s|s.len()<=4096).map(|s|Self::parse(&s)).unwrap_or_default()}
    pub fn save(self)->io::Result<()>{
        let path=Self::path().ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"HOME not set"))?;
        let dir=path.parent().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"Invalid settings path"))?;
        fs::create_dir_all(dir)?;
        let tmp=dir.join(format!(".preferences.{}.tmp",std::process::id()));
        let mut file=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        let result=(||{file.write_all(self.serialize().as_bytes())?;file.sync_all()?;fs::rename(&tmp,&path)})();
        if result.is_err(){let _=fs::remove_file(tmp);}
        result
    }
}
pub fn smooth(t:f64)->f64{let t=t.clamp(0.,1.);t*t*t*(t*(6.*t-15.)+10.)}
pub fn dimensions(progress:f64,size:f64)->(f64,f64){let e=smooth(progress);(size+(MENU_W as f64-size)*e,size+(MENU_H as f64-size)*e)}
pub fn placement(p:Prefs,w:i32,h:i32)->(i32,i32,i32,i32){
    let size=p.size();
    let margin=if p.voice_input{28}else{14};
    let x=margin+((w-size-2*margin).max(0) as f64*p.pos_x as f64/1000.).round() as i32;
    let y=12+((h-size-24).max(0) as f64*p.pos_y as f64/1000.).round() as i32;
    let menu_x=(x+size-MENU_W).clamp(0,(w-MENU_W).max(0));
    let menu_y=y.clamp(0,(h-MENU_H).max(0));
    (x,y,menu_x,menu_y)
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Hit{Eyes,Tests,UiSpeed(usize),Drop,Open,Close,Edit,Notify,Follow,Speed(usize),Shape,Palette,Accessory,MenuColor,Size(usize),Position(u16,u16),Reset,Back,None}
pub fn hit(x:f64,y:f64,progress:f64,open:bool)->Hit{
    if !x.is_finite()||!y.is_finite()||x<0.||y<0.||x>MENU_W as f64||y>MENU_H as f64{return Hit::None}
    if !open && progress<=0.01 {return if x>=MENU_W as f64-34. && y<=34.{Hit::Open}else{Hit::None}}
    if !open || progress<0.98{return Hit::None}
    if (x>=305. && y<=40.)||(x<108. && y>25. && y<410.){return Hit::Close}
    if x>=118. && y>=42. && y<74.{return Hit::Edit}
    if x>=118. && y>=74. && y<106.{return Hit::Notify}
    if x>=118. && y>=106. && y<138.{return Hit::Follow}
    if x>=118. && x<=328.{
        let n=((x-132.)/45.).round().clamp(0.,4.) as usize;
        return match y as i32 {
            138..=179 => Hit::Speed(n),
            180..=222 => Hit::UiSpeed(n),
            230..=263 => Hit::Shape,264..=297 => Hit::Eyes,
            298..=331 => Hit::Accessory,332..=365 => Hit::Palette,
            374..=405 if x>=259. => Hit::Drop,
            374..=405 => Hit::Tests,
            _=>Hit::None
        };
    }
    Hit::None
}
pub fn edit_hit(x:f64,y:f64)->Hit{
    if !x.is_finite()||!y.is_finite(){return Hit::None}
    if x>=305.&&y<=40.{return Hit::Back}
    if x>=125.&&x<=322.&&y>=77.&&y<=112.{return Hit::Size(((x-132.)/45.).round().clamp(0.,4.) as usize)}
    if x>=125.&&x<=323.&&y>=155.&&y<=270.{return Hit::Position(((x-125.)/198.*1000.).round() as u16,((y-155.)/115.*1000.).round() as u16)}
    if x>=123.&&x<=323.&&y>=290.&&y<319.{return Hit::Palette}
    if x>=123.&&x<=323.&&y>=322.&&y<351.{return Hit::MenuColor}
    if x>=123.&&x<=323.&&y>=355.&&y<384.{return Hit::Reset}
    if x>=123.&&x<=323.&&y>=386.&&y<418.{return Hit::Back}
    Hit::None
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn settings_roundtrip(){
        let p=Prefs{volume:65,voice_input:true,auto_notify:false,follow_cursor:true,speed_index:4,ui_index:2,eyes:5,shape:2,palette:4,accessory:1,size_index:4,pos_x:123,pos_y:456,menu_color:6,wallpaper:None};
        assert_eq!(Prefs::parse(&p.serialize()),p);
        assert_eq!(Prefs::parse("speed=999\nheadphones=no"),Prefs::default());
    }
    #[test]fn legacy_and_rates(){
        let mut p=Prefs::parse("speed=1\naccessory=3\nshape=0");
        assert_eq!(p.ui_speed(),1.0);assert_eq!(p.eyes,0);
        let before=p.speed();p.ui_index=4;assert_eq!(p.speed(),before);
        for shape in 0..SHAPES.len(){for accessory in 0..ACCESSORY_NAMES.len(){for eyes in 0..EYES.len(){
            let q=Prefs{shape,accessory,eyes,..p};assert_eq!(Prefs::parse(&q.serialize()),q);
        }}}
    }
    #[test]fn panel_hits(){
        assert_eq!(hit(332.,17.,0.,false),Hit::Open);
        assert_eq!(hit(5.,17.,0.,false),Hit::None);
        assert_eq!(hit(330.,16.,1.,true),Hit::Close);
        assert_eq!(hit(280.,58.,1.,true),Hit::Edit);
        assert_eq!(hit(280.,86.,1.,true),Hit::Notify);
        assert_eq!(hit(280.,122.,1.,true),Hit::Follow);
        for (y,hit_kind) in [(165.,Hit::Speed(2)),(209.,Hit::UiSpeed(2)),(240.,Hit::Shape),
            (278.,Hit::Eyes),(316.,Hit::Accessory),(350.,Hit::Palette),(382.,Hit::Tests)]{
            assert_eq!(hit(222.,y,1.,true),hit_kind);
        }
        assert_eq!(hit(287.,389.,1.,true),Hit::Drop);
        assert_eq!(hit(280.,58.,0.4,true),Hit::None);
    }
    #[test]fn editing(){
        let p=Prefs::parse("headphones=true\naccessory=0");assert_eq!(p.accessory,3);
        assert_eq!(Prefs::parse("headphones=false\naccessory=0").accessory,0);
        assert_eq!(Prefs::parse("headphones=true\naccessory=1").accessory,1);
        assert_eq!(edit_hit(125.,155.),Hit::Position(0,0));assert_eq!(edit_hit(323.,270.),Hit::Position(1000,1000));
        assert_eq!(edit_hit(312.,95.),Hit::Size(4));
        let p=Prefs{palette:5,menu_color:0,wallpaper:Some([10,120,240]),..Prefs::default()};
        assert_eq!(p.avatar_color(),p.tint());
        assert_ne!(Prefs{menu_color:1,..p}.tint(),p.avatar_color());
        assert_eq!(Prefs{menu_color:7,..p}.tint(),p.avatar_color());
        for x in [0,500,1000]{for y in [0,500,1000]{
            let p=Prefs{pos_x:x,pos_y:y,size_index:4,..Prefs::default()};
            let(a,b,c,d)=placement(p,1920,1080);
            assert!(a>=0&&b>=0&&a+p.size()<=1920&&b+p.size()<=1080&&c>=0&&d>=0&&c+MENU_W<=1920&&d+MENU_H<=1080);
        }}
    }
    #[test]fn geometry(){assert_eq!(dimensions(0.,34.),(34.,34.));assert_eq!(dimensions(1.,34.),(344.,420.));}
}
