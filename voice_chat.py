"""Local, single-client, wake-word voice link. No HTTP, no browser credentials."""
import json
import os
from pathlib import Path
import re
import socket
import stat
import errno
import threading
import time
import secrets
import shutil
import subprocess

LIMIT=32768

def socket_path():
    root=Path(os.environ.get("XDG_RUNTIME_DIR") or "/run/user/"+str(os.getuid()))
    if not root.is_dir() or root.stat().st_uid!=os.getuid() or root.stat().st_mode & 0o077:
        raise RuntimeError("Небезопасный XDG_RUNTIME_DIR")
    return root/"pixs-voice-chat.sock"

def wake(text):
    m=re.match(r"^\s*(?:эй[\s,]+)?(?:пикс|pixs|pix)(?=$|[\s,:.!?—-])[,\s:!.?—-]*(.*?)\s*$",text,re.I)
    return m.group(1).strip() if m else None

def encode(obj):
    b=json.dumps(obj,ensure_ascii=False,separators=(",",":")).encode()+b"\n"
    if len(b)>LIMIT: raise ValueError("message too large")
    return b

class Link:
    def __init__(self,stop,emit):
        self.stop=stop;self.emit=emit;self.lock=threading.Lock()
        self.client=None;self.pending=None;self.phase="";self.auto=False;self.deadline=0.;self.cooldown=0.
        self.server=None;self.thread=None;self.path=socket_path()
        self.server=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
        try:
            self.server.bind(str(self.path))
        except OSError as error:
            try:
                info=self.path.lstat()
                if error.errno!=errno.EADDRINUSE or not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.getuid():raise error
                probe=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
                try:
                    probe.connect(str(self.path))
                    raise RuntimeError("Другой мост Pixs уже активен")
                except ConnectionRefusedError:
                    self.path.unlink()
                finally:probe.close()
                self.server.bind(str(self.path))
            except Exception:
                self.server.close();self.server=None
                raise RuntimeError("Голосовой мост не удалось запустить")
        os.chmod(self.path,0o600);self.server.listen(1);self.server.settimeout(.2)
        self.thread=threading.Thread(target=self.run,daemon=True);self.thread.start()

    def _restore(self):
        if self.phase=="ask" and getattr(self,"recover",""):
            self.emit("TEXT",self.recover)
        self.recover=""
        self.manual=""

    def busy(self):
        with self.lock:
            if self.pending and time.monotonic()>self.deadline:
                self._restore()
                self.pending=None;self.cooldown=time.monotonic()+1
                self.emit("NOTICE","Нет подтверждения от ChatGPT. Проверь чат перед повтором.")
            return bool(self.pending) or time.monotonic()<self.cooldown

    def speaking(self):
        self.busy()
        with self.lock:
            return (bool(self.pending) and self.phase in ("reply","speaking")) or time.monotonic()<self.cooldown

    def mode(self,auto):
        with self.lock:
            self.armed=0.
            self.auto=bool(auto and self.client)
            self.emit("MODE","auto" if self.auto else "wake")
            self.emit("NOTICE","Автоотправка включена: любая фраза отправляется" if self.auto else ("Скажи «Пикс, …»" if self.client else "Подключи вкладку ChatGPT через расширение Pixs"))

    def route(self):
        # A phrase belongs to the tab and opt-in mode at speech onset.
        with self.lock:
            return self.client,self.auto,bool(self.pending)

    def request(self,text,manual=False,route=None):
        with self.lock:
            if route is not None and (route[0] is not self.client or route[1]!=self.auto or route[2]):
                self.emit("NOTICE","Чат сменился или был занят. Фраза в черновике.")
                return False
            prompt=text.strip() if manual else wake(text)
            if not manual and self.auto and prompt is None:prompt=text.strip()
            if not self.client:
                self.emit("NOTICE","ChatGPT не подключён. Текст в черновике")
                return False
            if prompt is None and not manual and time.monotonic()<getattr(self,"armed",0.):
                prompt=text.strip()
            self.armed=0.
            if prompt is None:
                self.emit("NOTICE","Черновик: скажи «Пикс, …» или нажми «Отправить»")
                return False
            if not prompt:
                if not manual and not self.pending:
                    self.armed=time.monotonic()+6
                    self.emit("NOTICE","Слушаю просьбу ещё 6 секунд…")
                return True
            if self.pending or time.monotonic()<self.cooldown:
                self.emit("NOTICE","Чат занят. Новая фраза осталась в черновике.")
                return False
            ident=secrets.token_hex(12)
            try:self.client.sendall(encode({"op":"ask","id":ident,"text":prompt[:600]}))
            except OSError:
                self.emit("NOTICE","Связь с вкладкой потеряна. Черновик сохранён")
                return False
            self.pending=ident;self.phase="ask";self.deadline=time.monotonic()+25
            self.recover="" if manual else prompt
            self.manual=prompt if manual else ""
            self.emit("NOTICE","Отправляю в ChatGPT…")
            return True

    def incoming(self,obj):
        with self.lock:
            if not self.pending or obj.get("id")!=self.pending:return
            op=obj.get("op")
            if op=="sent" and self.phase=="ask":
                self.phase="sent";self.deadline=time.monotonic()+240
                if self.manual:self.emit("SENT",self.manual)
                self.recover=self.manual=""
                self.emit("NOTICE","ChatGPT отвечает…")
            elif op=="reply" and self.phase=="sent":
                text=obj.get("text")
                if isinstance(text,str) and text.strip():
                    self.phase="reply";self.deadline=time.monotonic()+130
                    self.emit("ANSWER",text.strip()[:500].encode()[:1100].decode("utf-8","ignore"))
                    self.emit("NOTICE","Озвучиваю ответ…")
            elif op=="fallback" and self.phase=="reply":
                text=obj.get("text")
                if isinstance(text,str) and text.strip() and text==text[:2400]:
                    ident=self.pending;self.phase="speaking"
                    threading.Thread(target=self.speak,args=(ident,text),daemon=True).start()
            elif op=="error" or (op=="finished" and self.phase=="reply"):
                self._restore()
                self.pending=None;self.cooldown=time.monotonic()+(0 if op=="error" else 1)
                status=obj.get("message","")
                self.emit("NOTICE",status[:180] if isinstance(status,str) and status else "Слушаю…")

    def speak(self,ident,text):
        engine=shutil.which("espeak-ng") or shutil.which("espeak")
        spoken=False
        if engine:
            try:
                p=subprocess.Popen([engine,"-v","ru","--stdin"],stdin=subprocess.PIPE,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
                p.stdin.write(text.encode("utf-8"));p.stdin.close()
                deadline=time.monotonic()+120
                while p.poll() is None and not self.stop.wait(.2) and time.monotonic()<deadline:
                    with self.lock:
                        if self.pending!=ident:break
                spoken=p.poll()==0
                if p.poll() is None:p.terminate()
                try:p.wait(timeout=1)
                except subprocess.TimeoutExpired:p.kill();p.wait()
            except OSError:pass
        with self.lock:
            if self.pending==ident:
                self.pending=None;self.cooldown=time.monotonic()+2
                self.emit("NOTICE","Слушаю…" if spoken else "Ответ в чате. Для озвучивания установи espeak-ng.")
    
    def run(self):
        while not self.stop.is_set():
            try:conn,_=self.server.accept()
            except (OSError, socket.timeout):continue
            conn.settimeout(.2)
            # Linux peer credentials: this is a same-user-only connection.
            import struct
            try:
                _,uid,_=struct.unpack("3i",conn.getsockopt(socket.SOL_SOCKET,socket.SO_PEERCRED,12))
                if uid!=os.getuid():conn.close();continue
            except OSError:conn.close();continue
            with self.lock:
                self.client=conn;self.auto=False;self.armed=0.;self.cooldown=0.
            try:conn.sendall(encode({"op":"connected"}))
            except OSError:
                with self.lock:self.client=None
                conn.close();continue
            self.emit("LINK","on")
            self.emit("MODE","wake")
            self.emit("NOTICE","ChatGPT подключён. Скажи «Пикс, …»")
            buf=b""
            try:
                while not self.stop.is_set():
                    try:chunk=conn.recv(4096)
                    except socket.timeout:continue
                    if not chunk:break
                    buf+=chunk
                    if len(buf)>LIMIT:break
                    while b"\n" in buf:
                        line,buf=buf.split(b"\n",1)
                        obj=json.loads(line)
                        if isinstance(obj,dict):self.incoming(obj)
            except (OSError,ValueError):pass
            finally:
                with self.lock:
                    self._restore()
                    self.client=None;self.pending=None;self.auto=False;self.armed=0.;self.cooldown=0.
                conn.close()
                if not self.stop.is_set():
                    self.emit("LINK","off");self.emit("MODE","wake");self.emit("NOTICE","Вкладка отключена. Диктовка работает.")
    def close(self):
        if self.server:
            self.server.close()
        with self.lock:
            if self.client:
                try:self.client.shutdown(socket.SHUT_RDWR)
                except OSError:pass
        if self.thread:self.thread.join(timeout=1)
        self.path.unlink(missing_ok=True)
