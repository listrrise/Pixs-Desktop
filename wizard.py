#!/usr/bin/env python3
"""Pixs first-run assistant: setup, personalized avatar, and local AI chat."""
import argparse, contextlib, json, math, os, socket, subprocess, sys, tempfile, threading, time
from pathlib import Path
from urllib.parse import urlencode
import gi
gi.require_version("Gtk","3.0")
from gi.repository import Gtk, Gdk, GLib
import cairo
import bridge
import local_ai
import wallpaper

ROOT=Path(__file__).resolve().parent
CONFIG=Path(os.environ.get("XDG_CONFIG_HOME") or Path.home()/".config")/"pixs-desktop"
PREF=CONFIG/"preferences.conf"
PROFILE=CONFIG/"connection.json"
HOST=socket.gethostname()+"-cursor"
URL="https://mcp.sentinelx.app/auth/dashboard/enroll?"+urlencode({"host_id":HOST})
DEFAULTS={"volume":"35","voice_input":"false","auto_notify":"true","follow_cursor":"false","speed":"1","ui_speed":"3","eyes":"0","shape":"0","palette":"0","accessory":"3","size":"0","pos_x":"1000","pos_y":"0","menu_color":"0"}
COLORS=[(.60,.28,.96),(.18,.65,.95),(.95,.30,.57),(.14,.80,.55),(.99,.67,.21)]
SHAPES=["Ромб","Сфера","Куб","Капсула","Капля"]
EYES=["Звёзды","Искры","Сердца","Крестики","Ромбы","Дуги"]
PALETTES=["Фиолетовый","Голубой","Розовый","Мятный","Янтарный","Обои"]
ACCESSORIES=["Нет","Ушки","Антенна","Наушники","Корона","Бант","Росток","Нимб","Кепка","Заяц","Цветок"]
MENU_COLORS=["Как Пикс","Графит","Фиолетовый","Голубой","Розовый","Мятный","Янтарный","Обои"]

def save(path,data):
    CONFIG.mkdir(mode=0o700,parents=True,exist_ok=True)
    fd,tmp=tempfile.mkstemp(dir=CONFIG)
    try:
        with os.fdopen(fd,"w") as f: f.write(data); f.flush(); os.fsync(f.fileno())
        os.replace(tmp,path)
    finally:
        if os.path.exists(tmp): os.unlink(tmp)

def preferences():
    out=DEFAULTS.copy();legacy=None;accessory=None
    if PREF.exists():
        for line in PREF.read_text().splitlines():
            key,sep,val=line.partition("=")
            if not sep:continue
            if key=="headphones" and val in ("true","false"):legacy=val=="true";continue
            if key not in out:continue
            if key in ("voice_input","auto_notify","follow_cursor") and val in ("true","false"):out[key]=val
            elif val.isascii() and val.isdigit() and int(val)<{"volume":101,"speed":5,"ui_speed":5,"eyes":6,"shape":5,"palette":6,"accessory":11,"size":5,"pos_x":1001,"pos_y":1001,"menu_color":8}.get(key,0):
                out[key]=val
                if key=="accessory":accessory=val
    if legacy is not None and accessory in (None,"0"):out["accessory"]="3" if legacy else "0"
    return out

def pref_save(p): save(PREF,"".join(k+"="+v+"\n" for k,v in p.items()))

def profile():
    try:
        p=json.loads(PROFILE.read_text())
        if not isinstance(p,dict):return None
        if p.get("mode")=="local": return local_ai.profile(p)
        if p.get("mode")=="chatgpt": return p
    except (OSError,ValueError): pass
    return None

def enroll(code):
    if os.getuid()==0: raise RuntimeError("Запускайте Pixs без sudo.")
    bridge.private_dir()
    # Fixed executable and arguments; the input is never interpreted as a shell command.
    def quiet(args,timeout=180,input_text=None):
        p=subprocess.run(args,input=input_text,text=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=timeout)
        if p.returncode: raise RuntimeError("Не удалось выполнить этап SentinelX. Проверьте сеть и срок действия кода.")
    for repo,target in [(bridge.CORE_REPO,bridge.ROOT/"core"),(bridge.INSTALLER_REPO,bridge.ROOT/"installer")]:
        if target.exists():
            origin=subprocess.check_output(["git","-C",str(target),"remote","get-url","origin"],text=True).strip()
            if origin!=repo: raise RuntimeError("Неподходящий источник SentinelX.")
        else: quiet(["git","clone",repo,str(target)])
    if not bridge.VENV_PY.exists(): quiet([sys.executable,"-m","venv",str(bridge.ROOT/".venv")])
    quiet([str(bridge.VENV_PY),"-m","pip","install","-e",str(bridge.ROOT/"core")])
    bridge.prepare_sentinelx()
    quiet([str(bridge.VENV_PY),str(bridge.SCRIPT),"--check-sentinelx"])
    if not bridge.IDENTITY.exists():
        if not code: raise RuntimeError("Вставьте код подключения из SentinelX.")
        # Do not log, store, or pass code as an argument.
        quiet([sys.executable,str(bridge.ROOT/"installer/enroll.py"),"--hub","https://mcp.sentinelx.app",
               "--host-id",HOST,"--output",str(bridge.IDENTITY),"--mode","paste"],input_text=code+"\n")
    if bridge.IDENTITY.is_symlink() or not bridge.IDENTITY.is_file(): raise RuntimeError("Не получено подтверждение регистрации.")
    os.chmod(bridge.IDENTITY,0o600)

CSS=b"""
window {background: #15121c; color:#f4efff;}
label {color:#f4efff;}
label.hint {color:#aca3be; font-size: 13px;}
label.title {font-size: 28px; font-weight: 800;}
label.eyebrow {color:#b09ce0; font-size:11px; font-weight:700; letter-spacing:2px;}
button {background-image:none;background-color:#292334;color:#f4efff;border:1px solid #3c334d;border-radius:12px;padding:12px 16px;box-shadow:none;text-shadow:none;}
button:hover{background-color:#403155;}
button.primary {background:#9e69ee;color:#17101e;font-weight:700;border:0;}
button.primary:hover{background:#bc91ff;}
button:disabled {opacity:.45;}
entry,combobox button {background:#211b2c;color:#f4efff; border:1px solid #433653;border-radius:10px;padding:10px;}
frame {border:1px solid #382d48;border-radius:18px;}
switch:checked {background:#a879f5;}
"""

def label(s,style=None):
    l=Gtk.Label(label=s,xalign=0);l.set_line_wrap(True)
    if style:l.get_style_context().add_class(style)
    return l

def button(text,fn,primary=False):
    b=Gtk.Button(label=text);b.connect("clicked",lambda _:fn())
    if primary:b.get_style_context().add_class("primary")
    return b

def rounded(c,x,y,w,h,r):
    c.new_sub_path()
    for px,py,a in [(x+w-r,y+r,-math.pi/2),(x+w-r,y+h-r,0),(x+r,y+h-r,math.pi/2),(x+r,y+r,math.pi)]:
        c.arc(px,py,r,a,a+math.pi/2)
    c.close_path()

class Avatar(Gtk.DrawingArea):
    def __init__(self,prefs):
        super().__init__();self.prefs=prefs;self.start=time.monotonic();self.celebrate=0;self.wall_rgb=COLORS[0];self.wall_loading=False;self.last_wall=0
        self.set_size_request(240,250);GLib.timeout_add(33,self.tick);self.connect("draw",self.draw)
    def tick(self):
        if not self.get_parent():return False
        if int(self.prefs["palette"])==5 and time.monotonic()-self.last_wall>5 and not self.wall_loading:
            self.wall_loading=True;self.last_wall=time.monotonic()
            def work():
                rgb=COLORS[0]
                try:
                    p=wallpaper.wallpaper_path()
                    if p:rgb=tuple(v/255 for v in wallpaper.accent(p))
                except (OSError,ValueError):pass
                GLib.idle_add(finish,rgb)
            def finish(rgb):self.wall_rgb=rgb;self.wall_loading=False;return False
            threading.Thread(target=work,daemon=True).start()
        self.queue_draw();return True
    def cheer(self):self.celebrate=time.monotonic()
    def draw(self,w,c):
        t=time.monotonic()-self.start
        c.translate(w.get_allocated_width()/2,w.get_allocated_height()/2)
        r=min(w.get_allocated_width(),w.get_allocated_height())*.26
        c.translate(0,math.sin(t*1.3)*5)
        c.scale(r,r)
        if self.celebrate and (elapsed:=time.monotonic()-self.celebrate)<1.9:
            c.rotate(math.sin(elapsed*3)*.36);c.scale(.7+.3*abs(math.cos(elapsed*3.2)),1)
        else:c.rotate(math.sin(t*.65)*.06)
        rgb=self.wall_rgb if int(self.prefs["palette"])==5 else COLORS[int(self.prefs["palette"])]
        c.save();shape=int(self.prefs["shape"])
        if shape==1:c.arc(0,0,.98,0,2*math.pi)
        elif shape==3:rounded(c,-1.05,-.69,2.1,1.38,.63)
        elif shape==4:
            c.move_to(0,-1.13)
            c.curve_to(-1.51,.1,-.84,1.,0,1.)
            c.curve_to(.84,1.,1.51,.1,0,-1.13)
        else:
            c.rotate(.63 if shape==0 else 0)
            rounded(c,-.78,-.78,1.56,1.56,.35)
        g=cairo.RadialGradient(-.38,-.48,.06,0,0,1.3)
        g.add_color_stop_rgb(0,*[min(1,x*.65+.55) for x in rgb])
        g.add_color_stop_rgb(.46,*rgb);g.add_color_stop_rgb(1,*[x*.43 for x in rgb])
        c.set_source(g);c.fill();c.restore()
        if self.prefs["accessory"]=="3":
            c.set_source_rgb(.95,.93,1);c.set_line_width(.11);c.arc(0,-.10,.99,math.pi,2*math.pi);c.stroke()
            for sign in (-1,1):
                rounded(c,sign*.91-.15,-.15,.30,.62,.14);c.fill()
        accessory=int(self.prefs["accessory"])
        if accessory==1:
            for sign in (-1,1):
                c.set_source_rgb(*rgb);c.arc(sign*.64,-.79,.24,0,2*math.pi);c.fill()
        if accessory==2:
            c.set_source_rgb(.9,.85,1);c.set_line_width(.09);c.move_to(0,-.86);c.line_to(0,-1.23);c.stroke()
            c.set_source_rgb(1,.79,.32);c.arc(0,-1.25,.13,0,2*math.pi);c.fill()
        def oval(x,y,rx,ry,col,angle=0):
            c.save();c.translate(x,y);c.rotate(angle);c.scale(rx,ry)
            c.arc(0,0,1,0,math.tau);c.set_source_rgb(*col);c.fill();c.restore()
        gold=(1,.76,.14);white=(1,.98,1);pink=(1,.26,.49)
        if accessory==4:
            c.set_source_rgb(*gold)
            for x,y in [(-.42,-.75),(-.58,-1.23),(-.22,-.97),(0,-1.32),(.22,-.97),(.58,-1.23),(.42,-.75)]:c.line_to(x,y)
            c.close_path();c.fill()
        elif accessory==5:
            for k in (-1,1):oval(.39+k*.21,-.78,.22,.18,pink,k*.4)
            oval(.39,-.78,.1,.1,white)
        elif accessory==6:
            for k in (-1,1):oval(k*.18,-1.,.28,.116,(.36,.9,.23),-k*.48)
        elif accessory==7:
            c.save();c.translate(0,-1.21);c.scale(1,.25);c.arc(0,0,.61,0,math.tau);c.set_source_rgb(*gold);c.set_line_width(.14);c.stroke();c.restore()
        elif accessory==8:
            oval(0,-.8,.76,.39,(.14,.42,.99));oval(.13,-.54,.78,.11,(.25,.62,1))
        elif accessory==9:
            for k in (-1,1):
                oval(k*.37,-.98,.16,.51,white,k*.24);oval(k*.37,-1.04,.085,.31,pink,k*.24)
        elif accessory==10:
            for i in range(6):oval(-.57+.20*math.cos(math.tau*i/6),-.61+.20*math.sin(math.tau*i/6),.14,.13,white)
            oval(-.57,-.61,.14,.14,gold)
        blink=max(.10,min(1,abs((t%4.5)-4.25)*8))
        for x in (-.34,.34):
            c.save();c.translate(x,.01);c.scale(1,blink)
            rounded(c,-.20,-.31,.40,.62,.19);c.set_source_rgb(.08,.06,.12);c.fill()
            c.set_source_rgb(1,1,1)
            kind=int(self.prefs["eyes"])
            if kind==0:
                for i in range(8):
                    angle=i*math.pi/4-math.pi/2;ra=.15 if i%2==0 else .06
                    (c.move_to if i==0 else c.line_to)(math.cos(angle)*ra-.022,math.sin(angle)*ra-.08)
                c.close_path();c.fill();c.arc(.085,.12,.046,0,2*math.pi);c.fill()
            elif kind==1:
                oval(-.03,-.07,.113,.113,white);oval(.05,.12,.046,.046,white)
            elif kind==2:
                c.set_source_rgb(1,.54,.70);c.move_to(0,.15)
                c.curve_to(-.30,-.04,-.10,-.23,0,-.10);c.curve_to(.10,-.23,.30,-.04,0,.15);c.fill()
            elif kind==3:
                c.set_line_width(.07)
                for k in [-1,1]:c.move_to(-.12,k*.12);c.line_to(.12,-k*.12);c.stroke()
            elif kind==4:
                for u,v in [(0,-.18),(.13,0),(0,.18),(-.13,0)]:c.line_to(u,v)
                c.close_path();c.fill()
            else:c.arc(0,.06,.12,math.pi,math.tau);c.set_line_width(.065);c.stroke()
            c.restore()
        return True

class Wizard:
    def __init__(self,custom=False):
        self.prefs=preferences();self.mode=None;self.model=None;self.busy=False;self.custom=custom
        self.window=Gtk.Window(title="Pixs Desktop")
        self.window.set_default_size(710,525);self.window.set_position(Gtk.WindowPosition.CENTER)
        self.window.connect("delete-event",self.close)
        self.window.set_border_width(28)
        self.root=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=18);self.window.add(self.root)
        self.avatar=None;self.child=None
        (self.appearance if custom else self.choose)()
        self.window.show_all()
    def close(self,*_):
        if self.busy:return True
        Gtk.main_quit();return False
    def clear(self,step,title,hint):
        for ch in self.root.get_children():self.root.remove(ch)
        self.root.pack_start(label("PIXS DESKTOP     /     "+step,"eyebrow"),False,False,0)
        self.root.pack_start(label(title,"title"),False,False,0)
        self.root.pack_start(label(hint,"hint"),False,False,0)
        self.body=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12);self.root.pack_start(self.body,True,True,0)
        self.status=label("","hint");self.root.pack_end(self.status,False,False,0)
    def add(self,w,expand=False):self.body.pack_start(w,expand,expand,0)
    def refresh(self):self.window.show_all()
    def choose(self):
        self.clear("01 / 03","Кто будет твоим ИИ?","Выбери один способ. Настройки и разрешения останутся под твоим контролем.")
        self.add(button("Локальная модель   •   Ollama / llama.cpp",lambda:self.select("local"),True))
        self.add(label("Находит модели на 127.0.0.1. Без облачного запроса. Для действий покажет подтверждение.","hint"))
        self.add(button("ChatGPT   •   SentinelX",lambda:self.select("chatgpt")))
        self.add(label("Управление из чата через ограниченный интерфейс. Свой аккаунт SentinelX и разрешение KDE.","hint"))
        self.add(button("Выйти",lambda:self.close()))
        self.refresh()
    def select(self,mode):self.mode=mode;self.appearance()
    def appearance(self):
        self.clear("ВНЕШНОСТЬ" if self.custom else "02 / 03","Познакомься с Пиксом","Настрой персонажа. Всё можно изменить позже в его меню.")
        row=Gtk.Box(spacing=22);self.add(row,True)
        self.avatar=Avatar(self.prefs);row.pack_start(self.avatar,True,True,0)
        fields=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=10);row.pack_start(fields,False,False,0)
        for key,title,values in [("shape","Форма",SHAPES),("eyes","Глаза",EYES),("palette","Цвет",PALETTES),("accessory","Аксессуар",ACCESSORIES),("menu_color","Цвет меню",MENU_COLORS)]:
            fields.pack_start(label(title,"hint"),False,False,0);combo=Gtk.ComboBoxText()
            for v in values:combo.append_text(v)
            combo.set_active(int(self.prefs[key]));combo.connect("changed",lambda w,k=key:self.change(k,str(w.get_active())))
            fields.pack_start(combo,False,False,0)
        nav=Gtk.Box(spacing=12);self.add(nav)
        if not self.custom:nav.pack_start(button("Назад",self.choose),False,False,0)
        nav.pack_end(button("Сохранить" if self.custom else "Продолжить",self.appearance_done,True),False,False,0)
        self.refresh()
    def change(self,key,val):self.prefs[key]=val;self.avatar.cheer()
    def appearance_done(self):
        pref_save(self.prefs)
        if self.custom:self.close()
        elif self.mode=="local":self.local_setup()
        else:self.chatgpt_setup()
    def async_job(self,fn,done,fail=None):
        if self.busy:return
        self.busy=True;self.body.set_sensitive(False)
        def run():
            try: value=fn()
            except Exception as e:GLib.idle_add(finish,None,str(e))
            else:GLib.idle_add(finish,value,None)
        def finish(value,error):
            self.busy=False;self.body.set_sensitive(True)
            if error:
                self.status.set_text(error)
                if fail:fail()
            else:done(value)
            return False
        threading.Thread(target=run,daemon=True).start()
    def local_setup(self):
        self.clear("03 / 03","Найдём локальную модель","Пикс проверяет Ollama и llama.cpp только на этом компьютере.")
        self.avatar=Avatar(self.prefs);self.avatar.set_size_request(160,115);self.add(self.avatar,True)
        self.combo=Gtk.ComboBoxText();self.add(self.combo);self.local_models=[]
        ports=Gtk.Box(spacing=8);ports.pack_start(label("Порт llama.cpp","hint"),True,True,0)
        self.llama_port=Gtk.Entry();self.llama_port.set_text("8080");self.llama_port.set_width_chars(7)
        ports.pack_end(self.llama_port,False,False,0);self.add(ports)
        self.add(button("Повторить поиск",self.find_models))
        self.add(label("Запусти llama-server с GGUF-моделью или Ollama. Можно изменить порт llama.cpp.","hint"))
        self.add(button("Подключить выбранную модель",self.local_done,True))
        self.add(button("Назад",self.appearance));self.refresh();self.find_models()
    def find_models(self):
        try: port=local_ai.port_number(self.llama_port.get_text().strip())
        except ValueError as e:self.status.set_text(str(e));return
        self.status.set_text("Ищу модели…")
        def found(result):
            items,errors=result;self.local_models=items;self.combo.remove_all()
            for item in items:
                self.combo.append_text(f"{local_ai.LABELS[item['backend']]} :{item['port']} — {local_ai.display_name(item['model'])}")
            if items:
                self.combo.set_active(0);self.avatar.cheer()
                self.status.set_text("Найдено моделей: "+str(len(items)))
            else:self.status.set_text("Модели не найдены. Проверь llama-server / Ollama и порт. "+ "; ".join(errors)[:240])
        self.async_job(lambda:local_ai.discover(port),found)
    def local_done(self):
        index=self.combo.get_active()
        if index<0 or index>=len(self.local_models):
            self.status.set_text("Сначала выбери найденную модель.");return
        self.finish(self.local_models[index])
    def chatgpt_setup(self):
        self.clear("03 / 03","Подключи ChatGPT","Пикс поможет подключить твой компьютер. Код остаётся в локальном установщике.")
        self.avatar=Avatar(self.prefs);self.avatar.set_size_request(150,120);self.add(self.avatar,True)
        self.add(label("1. В ChatGPT подключи приложение SentinelX в настройках своего аккаунта."))
        self.add(button("Открыть ChatGPT",lambda:Gtk.show_uri_on_window(self.window,"https://chatgpt.com/",Gdk.CURRENT_TIME)))
        self.add(label("2. В браузере войди в SentinelX, создай код подключения для этого компьютера."))
        self.add(button("Открыть SentinelX",self.open_enroll))
        self.code=Gtk.Entry();self.code.set_visibility(False);self.code.set_placeholder_text("Вставь код подключения SentinelX");self.add(self.code)
        self.add(button("3. Проверить и подключить",self.connect_sentinel,True))
        self.add(button("Назад",self.appearance));self.refresh()
        GLib.idle_add(self.open_enroll)
    def open_enroll(self):
        try: Gtk.show_uri_on_window(self.window,URL,Gdk.CURRENT_TIME)
        except GLib.Error: self.status.set_text("Открой в браузере: "+URL)
        return False
    def connect_sentinel(self):
        code=self.code.get_text().strip();self.code.set_text("")
        if not bridge.IDENTITY.exists() and not code:self.status.set_text("Нужен код из браузера.");return
        self.status.set_text("Пикс устанавливает и проверяет ограниченный агент…")
        self.async_job(lambda:enroll(code),lambda _:self.finish({"mode":"chatgpt"}))
    def finish(self,p):
        save(PROFILE,json.dumps(p)+"\n")
        self.avatar.cheer();self.status.set_text("Готово! Сейчас появится системное окно разрешения KDE.")
        self.body.set_sensitive(False)
        GLib.timeout_add(1200,lambda:(self.launch(p),False)[1])
    def launch(self,p):
        self.window.destroy()
        Gtk.main_quit()
        args=[str(ROOT/"pixs"),"start"]
        if p["mode"]=="local":args.append("--local")
        os.execv(args[0],args)

def main():
    parser=argparse.ArgumentParser();parser.add_argument("--customize",action="store_true");parser.add_argument("--force",action="store_true");parser.add_argument("--local-chat",action="store_true")
    args=parser.parse_args()
    provider=Gtk.CssProvider();provider.load_from_data(CSS)
    Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),provider,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
    p=profile()
    if args.local_chat or (p and p["mode"]=="local" and not args.force and not args.customize):
        if not p or p["mode"]!="local":raise RuntimeError("Сначала выбери локальную модель.")
        os.execv(str(ROOT/"pixs"),[str(ROOT/"pixs"),"start","--local"])
    elif not args.customize and not args.force and ((p and p["mode"]=="chatgpt") or (bridge.IDENTITY.is_file() and bridge.VENV_PY.is_file())):
        os.execv(str(ROOT/"pixs"),[str(ROOT/"pixs"),"start"])
    else:Wizard(args.customize)
    Gtk.main()

if __name__=="__main__":main()
