"""KDE Plasma Wayland input via the consent-based XDG RemoteDesktop portal."""
import os
import time
import uuid
from xml.etree import ElementTree
from gi.repository import Gio, GLib

BUS = "org.freedesktop.portal.Desktop"
PATH = "/org/freedesktop/portal/desktop"
REMOTE = "org.freedesktop.portal.RemoteDesktop"
CAST = "org.freedesktop.portal.ScreenCast"
REQUEST = "org.freedesktop.portal.Request"
SESSION = "org.freedesktop.portal.Session"
V = GLib.Variant

# Linux evdev codes, not X11 keycodes (+8). KWin's keyboard keysym
# injection can temporarily overwrite the XKB modifier mask. Send
# shortcuts through the keycode API instead, just like a physical keyboard.
MODIFIER_CODES={"ctrl":29,"shift":42,"alt":56,"altgr":100,"logo":125}
KEY_CODES={
    **dict(zip("1234567890",range(2,12))),
    **dict(zip("qwertyuiop",range(16,26))),
    **dict(zip("asdfghjkl",range(30,39))),
    **dict(zip("zxcvbnm",range(44,51))),
    "Escape":1,"minus":12,"equal":13,"BackSpace":14,"Tab":15,
    "bracketleft":26,"bracketright":27,"Return":28,"semicolon":39,
    "apostrophe":40,"grave":41,"backslash":43,"comma":51,"period":52,
    "slash":53,"space":57,"Print":99,"Home":102,"Up":103,"Page_Up":104,
    "Left":105,"Right":106,"End":107,"Down":108,"Page_Down":109,
    "Insert":110,"Delete":111,"Pause":119,"Menu":127,
    **{"F"+str(n):58+n for n in range(1,11)},
    "F11":87,"F12":88,**{"F"+str(n):170+n for n in range(13,25)},
}
KEY_SETTLE=.025

def shortcut_events(value):
    from bridge import key_args
    args=key_args(value)
    return [MODIFIER_CODES[args[i+1]] if arg=="-M" else KEY_CODES[args[i+1]]
            for i,arg in enumerate(args) if arg in ("-M","-k")]


def require_interfaces(bus):
    result=bus.call_sync(BUS,PATH,"org.freedesktop.DBus.Introspectable","Introspect",
                None,GLib.VariantType.new("(s)"),Gio.DBusCallFlags.NONE,5000,None)
    root=ElementTree.fromstring(result.unpack()[0])
    names={item.get("name") for item in root.findall("interface")}
    missing={REMOTE,CAST}-names
    if missing:
        raise RuntimeError("В KDE недоступны интерфейсы портала: "+", ".join(sorted(missing))+
                           ". Проверьте Plasma Wayland и настройку xdg-desktop-portal-kde. Управление не запущено.")

class Portal:
    def __init__(self):
        import gi
        gi.require_version("Gtk", "3.0")
        gi.require_version("Gst", "1.0")
        gi.require_version("GstVideo", "1.0")
        from gi.repository import Gtk, Gdk, Gst, GstVideo
        Gtk.init([])
        self.Gdk, self.Gst, self.GstVideo = Gdk, Gst, GstVideo
        Gst.init(None)
        display = Gdk.Display.get_default()
        if display is None or display.get_n_monitors() != 1:
            raise RuntimeError("KDE preview supports exactly one monitor.")
        geo = display.get_monitor(0).get_geometry()
        if geo.x != 0 or geo.y != 0:
            raise RuntimeError("Monitor origin must be 0,0.")
        self.width, self.height = geo.width, geo.height
        if not (480 <= self.width <= 16384 and 480 <= self.height <= 16384):
            raise RuntimeError("Unsupported monitor geometry.")
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.session = None
        self.closed = False
        self.sub = None
        self.held_keys = []
        try:
            require_interfaces(self.bus)
            result = self.request(REMOTE, "CreateSession", "(a{sv})", [],
                                  {"session_handle_token": V("s", "pixs_" + uuid.uuid4().hex)})
            self.session = result["session_handle"]
            self.sub = self.bus.signal_subscribe(BUS, SESSION,"Closed",self.session,None,
                         Gio.DBusSignalFlags.NONE,self._closed)
            self.request(REMOTE, "SelectDevices", "(oa{sv})", [self.session], {"types":V("u",3)})
            self.request(CAST, "SelectSources", "(oa{sv})", [self.session],
                         {"types":V("u",1),"multiple":V("b",False),"cursor_mode":V("u",1)})
            result = self.request(REMOTE, "Start", "(osa{sv})", [self.session,""], {})
            streams = result.get("streams", [])
            if result.get("devices",0)&3 != 3 or len(streams)!=1:
                raise RuntimeError("Both input devices and one screen must be authorized.")
            self.node, props = streams[0]
            logical = props.get("logical_size",props.get("size"))
            if not logical or tuple(logical)!=(self.width,self.height):
                raise RuntimeError("Portal and overlay logical geometry differ; use scale 100% if needed.")
        except BaseException:
            self.close()
            raise

    def _closed(self,*args):
        self.closed=True

    def request(self, iface, method, signature, prefix, options):
        token="pixs_"+uuid.uuid4().hex
        options=dict(options,handle_token=V("s",token))
        sender=self.bus.get_unique_name()[1:].replace(".","_")
        predicted=PATH+"/request/"+sender+"/"+token
        loop=GLib.MainLoop()
        results=[]
        def response(_bus,_sender,_path,_iface,_sig,params,*_):
            results.append(params.unpack())
            loop.quit()
        sub=self.bus.signal_subscribe(BUS,REQUEST,"Response",predicted,None,
                                     Gio.DBusSignalFlags.NONE,response)
        timeout=None
        request_path=predicted
        try:
            request_path,=self.bus.call_sync(BUS,PATH,iface,method,
                V(signature,tuple(prefix+[options])),GLib.VariantType.new("(o)"),
                Gio.DBusCallFlags.NONE,10000,None).unpack()
            if request_path!=predicted:
                raise RuntimeError("Portal returned an unexpected request path.")
            timeout=GLib.timeout_add_seconds(180,lambda: (loop.quit(),True)[1])
            if not results: loop.run()
            if not results:
                raise RuntimeError("Portal permission request timed out.")
            code,values=results[0]
            if code!=0:
                raise RuntimeError("Desktop permission was declined or cancelled.")
            return values
        finally:
            if timeout is not None: GLib.source_remove(timeout)
            self.bus.signal_unsubscribe(sub)
            if not results:
                try: self.bus.call_sync(BUS,request_path,REQUEST,"Close",None,None,Gio.DBusCallFlags.NONE,1000,None)
                except GLib.Error: pass

    def alive(self):
        context=GLib.MainContext.default()
        while context.pending(): context.iteration(False)
        return not self.closed

    def call(self, method, sig, *args):
        if not self.alive(): raise RuntimeError("KDE revoked desktop access.")
        return self.bus.call_sync(BUS,PATH,REMOTE,method,V("(oa{sv}"+sig+")",(self.session,{},*args)),
                                  None,Gio.DBusCallFlags.NONE,3000,None)

    def move(self,x,y):
        self.call("NotifyPointerMotionAbsolute","udd",self.node,x*self.width/1920,y*self.height/1080)

    def click(self,x,y,button,count):
        self.move(x,y)
        ev={"left":272,"right":273,"middle":274}[button]
        for i in range(count):
            if i: time.sleep(.08)
            self.call("NotifyPointerButton","iu",ev,1)
            self.call("NotifyPointerButton","iu",ev,0)

    def scroll(self,x,y,dx,dy):
        self.move(x,y)
        self.call("NotifyPointerAxis","dd",float(dx),float(dy))
        self.bus.call_sync(BUS,PATH,REMOTE,"NotifyPointerAxis",
                V("(oa{sv}dd)",(self.session,{"finish":V("b",True)},0.,0.)),None,Gio.DBusCallFlags.NONE,3000,None)

    def keysym(self,name):
        val=self.Gdk.keyval_from_name(name)
        if val==0 or val==0xffffff: raise RuntimeError("Unsupported keyboard symbol.")
        return val

    def _release_keys(self):
        # Even if one release fails, attempt every other pressed key.
        # Keep uncertain presses registered until their release is acknowledged.
        held=getattr(self,"held_keys",[])
        for attempt in range(2):
            for method,code in reversed(held.copy()):
                try:
                    self.call(method,"iu",code,0)
                except Exception:
                    continue
                held.remove((method,code))
                time.sleep(KEY_SETTLE)
            if not held:break
        return not held

    def _key_sequence(self,method,codes):
        if not self.alive():raise RuntimeError("KDE revoked desktop access.")
        if self.held_keys and not self._release_keys():
            self.close()
            raise RuntimeError("Не удалось освободить клавиши; сеанс остановлен.")
        try:
            for code in codes:
                # A timed-out D-Bus press may already have reached KWin.
                self.held_keys.append((method,code))
                self.call(method,"iu",code,1)
                time.sleep(KEY_SETTLE)
        finally:
            if not self._release_keys():
                self.close()
                raise RuntimeError("KDE не подтвердил освобождение клавиш; сеанс управления отключён.")

    def key(self,value):
        self._key_sequence("NotifyKeyboardKeycode",shortcut_events(value))

    def type(self,text):
        for char in text:
            code=self.Gdk.unicode_to_keyval(ord(char))
            if not code: raise RuntimeError("Unsupported character.")
            self._key_sequence("NotifyKeyboardKeysym",[code])

    def frame(self):
        from PIL import Image
        if not self.alive(): raise RuntimeError("Desktop permission was revoked.")
        result,fds=self.bus.call_with_unix_fd_list_sync(BUS,PATH,CAST,"OpenPipeWireRemote",
              V("(oa{sv})",(self.session,{})),GLib.VariantType.new("(h)"),Gio.DBusCallFlags.NONE,4000,None,None)
        fd=fds.get(result.unpack()[0])
        gst=self.Gst
        pipe=None
        try:
            pipe=gst.parse_launch(f"pipewiresrc fd={fd} path={self.node} ! videoconvert ! videoscale ! "
                     "video/x-raw,format=RGB,width=1920,height=1080,pixel-aspect-ratio=1/1 ! "
                     "appsink name=frame max-buffers=1 drop=true sync=false")
            pipe.set_state(gst.State.PLAYING)
            sample=pipe.get_by_name("frame").emit("try-pull-sample",5*gst.SECOND)
            if sample is None: raise RuntimeError("PipeWire did not supply a frame.")
            vi=self.GstVideo.VideoInfo.new_from_caps(sample.get_caps())
            buf=sample.get_buffer()
            ok,data=buf.map(gst.MapFlags.READ)
            if not ok: raise RuntimeError("Cannot map PipeWire frame.")
            try:
                return Image.frombytes("RGB",(vi.width,vi.height),bytes(data.data)[vi.offset[0]:],"raw","RGB",vi.stride[0],1)
            finally: buf.unmap(data)
        finally:
            if pipe is not None: pipe.set_state(gst.State.NULL)
            try: os.close(fd)
            except OSError: pass

    def close(self):
        if self.session and not self.closed:self._release_keys()
        self.closed=True
        if self.sub is not None:
            self.bus.signal_unsubscribe(self.sub); self.sub=None
        if self.session:
            try: self.bus.call_sync(BUS,self.session,SESSION,"Close",None,None,Gio.DBusCallFlags.NONE,2000,None)
            except GLib.Error: pass
            self.session=None
