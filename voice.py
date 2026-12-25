#!/usr/bin/env python3
"""Opt-in local dictation. Network is used only for dependency downloads."""
import array
import collections
import math
import hashlib
import json
import platform
import re
import urllib.request
import os
from pathlib import Path
import queue
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import wave
import voice_chat

RATE = 16000
FRAME = 3200  # 100 ms of signed 16-bit mono PCM
MAX_FRAMES = 150
SILENCE = 8

RELEASE = "1.4.9"
MODEL_URL = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin"
MODEL_SHA = "465707469ff3a37a2b9b8d8f89f2f99de7299dac"

def data_root():
    return Path(os.environ.get("XDG_DATA_HOME") or Path.home()/".local/share")/"pixs-desktop"

def model_path():
    return Path(os.environ.get("PIXS_WHISPER_MODEL") or data_root()/"voice/ggml-base.bin").expanduser()

def executable(path):
    return bool(path and Path(path).is_file() and os.access(path,os.X_OK))

def find_cli():
    override=os.environ.get("PIXS_WHISPER_CLI")
    if override:
        resolved=shutil.which(override)
        if not executable(resolved): raise RuntimeError("PIXS_WHISPER_CLI: файл не найден или не исполняется")
        return resolved
    for p in (Path(__file__).resolve().parent/"voice-bin/whisper-cli",data_root()/"voice-bin/whisper-cli",data_root()/"voice"/RELEASE/"whisper-cli",data_root()/"voice"/"1.4.8"/"whisper-cli",shutil.which("whisper-cli")):
        if executable(p): return str(p)
    return None

def recorder_command():
    if p:=shutil.which("parec"):
        return [p,"--raw","--format=s16le","--rate=16000","--channels=1","--latency-msec=100","--client-name=Pixs Desktop"]
    if p:=shutil.which("pw-record"):
        return [p,"--raw","--format=s16","--rate=16000","--channels=1","--latency=100ms","-"]
    raise RuntimeError("Нужен звук PipeWire или PulseAudio: установи pipewire либо libpulse.")

def dependencies():
    cli=find_cli()
    recorder=recorder_command()
    model=model_path()
    if not cli or not model.is_file():
        raise RuntimeError("Whisper или модель не установлены")
    return cli,recorder,model

class Cancelled(Exception): pass

def check_stop(stop):
    if stop.is_set(): raise Cancelled()

def download(url,target,expected,algorithm,limit,stop,progress,label,expected_size=None):
    """Atomic verified HTTPS download; never activate partially downloaded data."""
    check_stop(stop)
    target.parent.mkdir(parents=True,exist_ok=True)
    fd,tmp=tempfile.mkstemp(prefix=".pixs-download-",dir=target.parent)
    try:
        req=urllib.request.Request(url,headers={"User-Agent":"Pixs-Desktop/"+RELEASE})
        digest=hashlib.new(algorithm)
        with os.fdopen(fd,"wb") as file, urllib.request.urlopen(req,timeout=12) as response:
            size=expected_size or int(response.headers.get("Content-Length",0) or 0)
            total=0;last=0.
            while True:
                check_stop(stop)
                chunk=response.read(256*1024)
                if not chunk: break
                total+=len(chunk)
                if total>limit: raise RuntimeError("Файл слишком большой")
                digest.update(chunk);file.write(chunk)
                now=time.monotonic()
                if now-last>=.4:
                    progress(f"{label}: {min(100,total*100//size)}%" if size else f"{label}: {total//1048576} МиБ")
                    last=now
        check_stop(stop)
        if (expected_size is not None and total!=expected_size) or digest.hexdigest()!=expected:
            raise RuntimeError("Контрольная сумма скачанного файла не совпала")
        os.replace(tmp,target)
    finally:
        Path(tmp).unlink(missing_ok=True)

def prepare_model(stop,progress):
    target=model_path()
    if target.is_file(): return
    if os.environ.get("PIXS_WHISPER_MODEL"):
        raise RuntimeError("Модель из PIXS_WHISPER_MODEL не найдена")
    progress("Скачиваю модель (~142 МиБ)…")
    download(MODEL_URL,target,MODEL_SHA,"sha1",160*1024*1024,stop,progress,"Модель")

def prepare_cli(stop,progress):
    if find_cli(): return
    if platform.machine() not in ("x86_64","amd64"):
        raise RuntimeError("Для этой архитектуры нужен свой whisper-cli")
    progress("Скачиваю движок Whisper…")
    name=f"Pixs-Desktop-{RELEASE}-x86_64.AppImage"
    url=f"https://github.com/listrrise/Pixs-Desktop/releases/download/v{RELEASE}-preview/{name}"
    req=urllib.request.Request(f"https://api.github.com/repos/listrrise/Pixs-Desktop/releases/tags/v{RELEASE}-preview",headers={"User-Agent":"Pixs-Desktop/"+RELEASE,"Accept":"application/vnd.github+json"})
    with urllib.request.urlopen(req,timeout=12) as response:
        release=json.loads(response.read(1024*1024))
    asset=next((x for x in release.get("assets",[]) if x.get("name")==name and x.get("browser_download_url")==url),None)
    digest=asset.get("digest","") if asset else ""
    if not isinstance(digest,str) or not re.fullmatch(r"sha256:[0-9a-f]{64}",digest):
        raise RuntimeError("Не удалось проверить релиз Whisper. Повтори позже.")
    size=asset.get("size")
    if not isinstance(size,int) or not 0<size<=64*1024*1024:
        raise RuntimeError("Недопустимый размер релиза")
    root=data_root()/"voice"/RELEASE
    root.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".pixs-engine-",dir=root) as work:
        work=Path(work)
        image=work/name
        download(url,image,digest[7:],"sha256",64*1024*1024,stop,progress,"Whisper",size)
        check_stop(stop)
        image.chmod(0o700)
        progress("Подготавливаю Whisper…")
        # Extract only files from the verified AppImage; do not launch the app.
        proc=subprocess.Popen([str(image),"--appimage-extract","usr/share/pixs/voice-bin/*"],cwd=work,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        try:
            deadline=time.monotonic()+45
            while proc.poll() is None and time.monotonic()<deadline:
                if stop.wait(.1): raise Cancelled()
            check_stop(stop)
            if proc.poll()!=0: raise RuntimeError("Не удалось распаковать Whisper")
        finally: terminate(proc)
        extracted=work/"squashfs-root/usr/share/pixs/voice-bin"
        cli=extracted/"whisper-cli"
        license=extracted/"LICENSE"
        if not executable(cli) or cli.is_symlink() or not license.is_file() or license.is_symlink():
            raise RuntimeError("В релизе нет Whisper")
        os.replace(license,root/"LICENSE")
        os.replace(cli,root/"whisper-cli")

def prepare(stop,progress):
    recorder_command()  # fail before download if there is no system audio backend
    check_stop(stop)
    prepare_cli(stop,progress)
    prepare_model(stop,progress)
    check_stop(stop)
    return dependencies()

def emit(kind, value=""):
    try:
        print(kind + (" "+value.encode("utf-8").hex() if value else ""), flush=True)
    except BrokenPipeError:
        pass

class Segmenter:
    """Bounded RAM-only segmentation; retain 200 ms of onset context."""
    def __init__(self):
        self.pre = collections.deque(maxlen=2)
        self.frames = []
        self.quiet = 0
        self.voiced = 0

    def feed(self, frame):
        samples = array.array("h", frame)
        if sys.byteorder != "little":
            samples.byteswap()
        rms = math.sqrt(sum(x*x for x in samples)/max(1,len(samples)))
        loud = rms >= 320
        if not self.frames:
            if not loud:
                self.pre.append(frame)
                return None
            self.frames = list(self.pre)
            self.pre.clear()
        self.frames.append(frame)
        self.quiet = 0 if loud else self.quiet+1
        self.voiced += int(loud)
        if self.quiet >= SILENCE or len(self.frames) >= MAX_FRAMES:
            data = b"".join(self.frames) if self.voiced >= 3 else None
            self.frames = []
            self.quiet = self.voiced = 0
            return data
        return None

def terminate(p):
    if p is None: return
    if p.poll() is None:
        p.terminate()
        try: p.wait(timeout=1)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
    else:
        p.wait()

def record():
    stop = threading.Event()
    work = queue.Queue(maxsize=2)
    capture = None
    worker = None
    link = None
    def watch_parent():
        # Closing the parent's pipe stops capture even if the UI crashes.
        try:
            for raw in sys.stdin.buffer:
                if raw.strip() in (b"STOP",b"X"):break
                if len(raw)>5000:continue
                command=raw.decode("ascii","ignore").strip()
                if command.startswith("MODE "):
                    if link:link.mode(command=="MODE AUTO")
                    else:emit("NOTICE","Подключи микрофон и вкладку ChatGPT")
                elif command.startswith("SEND "):
                    try:text=bytes.fromhex(command[5:]).decode("utf-8")
                    except ValueError:continue
                    if link:link.request(text,manual=True)
                    else:emit("NOTICE","ChatGPT не подключён. Черновик сохранён")
        finally:
            stop.set()
    threading.Thread(target=watch_parent, daemon=True).start()
    for sig in (signal.SIGTERM,signal.SIGINT):
        signal.signal(sig,lambda *_:stop.set())
    try:
        cli, recorder, model = prepare(stop,lambda msg:emit("SETUP",msg))
        if stop.is_set(): return
        if os.environ.get("PIXS_VOICE_CHATGPT")=="1":
            try:link=voice_chat.Link(stop,emit)
            except (OSError,RuntimeError) as e:emit("NOTICE",str(e))
        capture = subprocess.Popen(recorder,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
        def recognize():
            while not stop.is_set():
                try: pcm=work.get(timeout=.1)
                except queue.Empty: continue
                if link and link.busy():continue
                try:
                    runtime = os.environ.get("XDG_RUNTIME_DIR")
                    # Private temporary files, deleted after inference.
                    with tempfile.TemporaryDirectory(prefix="pixs-voice-",dir=runtime or None) as tmp:
                        path = Path(tmp)/"speech.wav"
                        prefix = Path(tmp)/"result"
                        with wave.open(str(path),"wb") as w:
                            w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE); w.writeframes(pcm)
                        p = subprocess.Popen([str(cli),"-m",str(model),"-f",str(path),"-l","auto","-nt","-otxt","-of",str(prefix)],stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
                        try:
                            deadline=time.monotonic()+120
                            while p.poll() is None and not stop.wait(.1) and time.monotonic()<deadline: pass
                            if stop.is_set(): return
                            if p.poll()!=0: raise RuntimeError("Whisper не смог распознать речь")
                            value=" ".join(prefix.with_suffix(".txt").read_text(encoding="utf-8").split())[:600].encode("utf-8")[:1200].decode("utf-8","ignore")
                            if value and not stop.is_set():
                                if link and link.busy():continue
                                if link and link.request(value):
                                    while True:
                                        try:work.get_nowait()
                                        except queue.Empty:break
                                else:emit("TEXT",value)
                        finally: terminate(p)
                except Exception as e:
                    if not stop.is_set(): emit("ERROR",str(e)[:250])
                    stop.set()
        worker=threading.Thread(target=recognize)
        worker.start()
        import select
        segmenter=Segmenter()
        buffer=bytearray()
        first=True
        last=time.monotonic()
        while not stop.is_set():
            if capture.poll() is not None: raise RuntimeError("Микрофон недоступен")
            if not select.select([capture.stdout],[],[],.1)[0]:
                if time.monotonic()-last>8: raise RuntimeError("Нет сигнала от микрофона")
                continue
            data=os.read(capture.stdout.fileno(),FRAME)
            if not data: raise RuntimeError("Микрофон отключён")
            last=time.monotonic()
            if first:
                emit("LISTENING");first=False
            buffer.extend(data)
            while len(buffer)>=FRAME:
                if link and link.busy():
                    segmenter=Segmenter();del buffer[:FRAME];continue
                piece=segmenter.feed(bytes(buffer[:FRAME]));del buffer[:FRAME]
                if piece:
                    try: work.put_nowait(piece)
                    except queue.Full: emit("NOTICE","Распознавание не успевает, фраза пропущена")
    except Exception as e:
        if not stop.is_set(): emit("ERROR",str(e)[:250])
    finally:
        stop.set()
        if link:link.close()
        terminate(capture)
        if worker: worker.join()

def setup(download=False):
    try:
        if download: prepare(threading.Event(),lambda msg:print(msg,flush=True))
        else: dependencies()
    except Exception as e:
        print(str(e));return 1
    print("Готово. Включи голос в настройках Пикса.")
    return 0

if __name__=="__main__":
    if sys.argv[1:]==["listen"]: record()
    elif sys.argv[1:] in (["setup"],["setup","--download"]): sys.exit(setup("--download" in sys.argv))
    else: sys.exit("Usage: voice.py listen|setup")
