//! Local-only preferences and geometry for the small settings panel.
use std::{fs,io::{self,Write},path::PathBuf,os::unix::fs::OpenOptionsExt};
pub const MENU_W:i32=344;
pub const MENU_H:i32=420;
pub const MARGIN_RIGHT:i32=14;
pub const MARGIN_TOP:i32=12;
pub const SPEEDS:[f64;5]=[0.5,0.65,0.8,1.0,1.25];
pub const TESTS:[(&str,&str);9]=[
    ("click","Клик"),("double_click","2 клика"),("move","Курсор"),
    ("type","Печать"),("scroll","Скролл"),("key","Клавиша"),
    ("screen","Экран"),("success","Готово"),("error","Ошибка"),
];
pub const TEST_X:f64=123.;
pub const TEST_Y:f64=228.;
pub const TEST_STEP_X:f64=68.;
pub const TEST_STEP_Y:f64=30.;
pub const TEST_W:f64=64.;
pub const TEST_H:f64=26.;
pub const SPEED_LABELS:[&str;5]=["0,5×","0,65×","0,8×","1×","1,25×"];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Prefs {pub headphones:bool,pub auto_notify:bool,pub follow_cursor:bool,pub speed_index:usize,pub shape:usize,pub palette:usize,pub accessory:usize}
impl Default for Prefs {fn default()->Self{Self{headphones:true,auto_notify:true,follow_cursor:false,speed_index:1,shape:0,palette:0,accessory:0}}}
impl Prefs {
    pub fn speed(self)->f64{SPEEDS[self.speed_index.min(SPEEDS.len()-1)]}
    pub fn parse(text:&str)->Self{
        let mut out=Self::default();
        for line in text.lines(){
            if let Some((key,value))=line.split_once('='){
                match (key,value){
                    ("headphones","true")=>out.headphones=true,("headphones","false")=>out.headphones=false,
                    ("auto_notify","true")=>out.auto_notify=true,("auto_notify","false")=>out.auto_notify=false,
                    ("follow_cursor","true")=>out.follow_cursor=true,("follow_cursor","false")=>out.follow_cursor=false,
                    ("speed",v)=>if let Ok(n)=v.parse::<usize>(){if n<SPEEDS.len(){out.speed_index=n}},
                    ("shape",v)=>if let Ok(n)=v.parse::<usize>(){if n<3{out.shape=n}},
                    ("palette",v)=>if let Ok(n)=v.parse::<usize>(){if n<5{out.palette=n}},
                    ("accessory",v)=>if let Ok(n)=v.parse::<usize>(){if n<3{out.accessory=n}},
                    _=>{}
                }
            }
        }
        out
    }
    fn serialize(self)->String{format!("headphones={}\nauto_notify={}\nfollow_cursor={}\nspeed={}\nshape={}\npalette={}\naccessory={}\n",self.headphones,self.auto_notify,self.follow_cursor,self.speed_index,self.shape,self.palette,self.accessory)}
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
pub fn dimensions(progress:f64)->(f64,f64){let e=smooth(progress);(34.+(MENU_W as f64-34.)*e,34.+(MENU_H as f64-34.)*e)}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Hit{Open,Close,Headphones,Notify,Follow,Speed(usize),Test(usize),Shape,Palette,Accessory,None}
pub fn hit(x:f64,y:f64,progress:f64,open:bool)->Hit{
    if !x.is_finite()||!y.is_finite()||x<0.||y<0.||x>MENU_W as f64||y>MENU_H as f64{return Hit::None}
    if !open && progress<=0.01 {return if x>=MENU_W as f64-34. && y<=34.{Hit::Open}else{Hit::None}}
    if !open || progress<0.98{return Hit::None}
    if (x>=305. && y<=40.)||(x<108. && y>25. && y<410.){return Hit::Close}
    if x>=118. && y>=42. && y<74.{return Hit::Headphones}
    if x>=118. && y>=74. && y<106.{return Hit::Notify}
    if x>=118. && y>=106. && y<138.{return Hit::Follow}
    if x>=122. && x<=324. && y>=158. && y<=197.{
        let n=((x-132.)/45.).round().clamp(0.,4.) as usize;return Hit::Speed(n)
    }
    for i in 0..TESTS.len(){
        let bx=TEST_X+(i%3) as f64*TEST_STEP_X;
        let by=TEST_Y+(i/3) as f64*TEST_STEP_Y;
        if x>=bx&&x<bx+TEST_W&&y>=by&&y<by+TEST_H{return Hit::Test(i)}
    }
    if x>=118. && y>=324. && y<352.{return Hit::Shape}
    if x>=118. && y>=352. && y<380.{return Hit::Palette}
    if x>=118. && y>=380. && y<410.{return Hit::Accessory}
    Hit::None
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn settings_roundtrip(){
        let p=Prefs{headphones:false,auto_notify:false,follow_cursor:true,speed_index:4,shape:2,palette:4,accessory:1};
        assert_eq!(Prefs::parse(&p.serialize()),p);
        assert_eq!(Prefs::parse("speed=999\nheadphones=no"),Prefs::default());
    }
    #[test]fn panel_hits(){
        assert_eq!(hit(332.,17.,0.,false),Hit::Open);
        assert_eq!(hit(5.,17.,0.,false),Hit::None);
        assert_eq!(hit(330.,16.,1.,true),Hit::Close);
        assert_eq!(hit(280.,58.,1.,true),Hit::Headphones);
        assert_eq!(hit(280.,86.,1.,true),Hit::Notify);
        assert_eq!(hit(280.,122.,1.,true),Hit::Follow);
        assert_eq!(hit(222.,180.,1.,true),Hit::Speed(2));
        assert_eq!(hit(332.,203.,1.,true),Hit::None);
        for i in 0..TESTS.len(){let x=TEST_X+(i%3) as f64*TEST_STEP_X+2.;let y=TEST_Y+(i/3) as f64*TEST_STEP_Y+2.;assert_eq!(hit(x,y,1.,true),Hit::Test(i));}
        assert_eq!(hit(189.,230.,1.,true),Hit::None);
        assert_eq!(hit(280.,58.,0.4,true),Hit::None);
        assert_eq!(hit(232.,336.,1.,true),Hit::Shape);
        assert_eq!(hit(232.,364.,1.,true),Hit::Palette);
        assert_eq!(hit(232.,393.,1.,true),Hit::Accessory);
    }
    #[test]fn geometry(){assert_eq!(dimensions(0.),(34.,34.));assert_eq!(dimensions(1.),(344.,420.));}
}
