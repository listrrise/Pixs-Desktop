#!/usr/bin/env python3
"""Opt-in local microphone dictation. No network calls, no remote RPC."""
import array
import collections
import math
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

RATE = 16000
FRAME = 3200  # 100 ms of signed 16-bit mono PCM
MAX_FRAMES = 150
SILENCE = 8

def model_path():
    root = Path(os.environ.get("XDG_DATA_HOME") or Path.home()/".local/share")
    return Path(os.environ.get("PIXS_WHISPER_MODEL") or root/"pixs-desktop/voice/ggml-base.bin").expanduser()

def dependencies():
    cli = os.environ.get("PIXS_WHISPER_CLI") or shutil.which("whisper-cli")
    recorder = shutil.which("parec")
    model = model_path()
    if not cli or not recorder or not model.is_file():
        raise RuntimeError("Нужны parec, whisper-cli и модель. Команда: pixs voice-setup")
    return cli, recorder, model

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
    def watch_parent():
        # Closing the parent's pipe stops capture even if the UI crashes.
        try:
            sys.stdin.buffer.read(1)
        finally:
            stop.set()
    threading.Thread(target=watch_parent, daemon=True).start()
    for sig in (signal.SIGTERM,signal.SIGINT):
        signal.signal(sig,lambda *_:stop.set())
    try:
        cli, recorder, model = dependencies()
        if stop.is_set(): return
        capture = subprocess.Popen([recorder,"--raw","--format=s16le","--rate=16000","--channels=1","--latency-msec=100","--client-name=Pixs Desktop"],stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
        def recognize():
            while not stop.is_set():
                try: pcm=work.get(timeout=.1)
                except queue.Empty: continue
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
                            if value and not stop.is_set(): emit("TEXT",value)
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
                piece=segmenter.feed(bytes(buffer[:FRAME]));del buffer[:FRAME]
                if piece:
                    try: work.put_nowait(piece)
                    except queue.Full: emit("NOTICE","Распознавание не успевает, фраза пропущена")
    except Exception as e:
        if not stop.is_set(): emit("ERROR",str(e)[:250])
    finally:
        stop.set()
        terminate(capture)
        if worker: worker.join()

def setup(download=False):
    if download and not model_path().exists():
        if os.environ.get("PIXS_WHISPER_MODEL"):
            sys.exit("Установи собственную модель по указанному пути вручную.")
        import hashlib
        import urllib.request
        target=model_path()
        target.parent.mkdir(parents=True,exist_ok=True)
        print("Скачиваю многоязычную модель Whisper (~142 МиБ)…",flush=True)
        fd,tmp=tempfile.mkstemp(prefix=".model-",dir=target.parent)
        try:
            digest=hashlib.sha1()
            with os.fdopen(fd,"wb") as file, urllib.request.urlopen("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",timeout=60) as response:
                total=0
                while chunk:=response.read(1024*1024):
                    total+=len(chunk)
                    if total>160*1024*1024: raise RuntimeError("Модель слишком большая")
                    digest.update(chunk);file.write(chunk)
            if digest.hexdigest()!="465707469ff3a37a2b9b8d8f89f2f99de7299dac":
                raise RuntimeError("Контрольная сумма модели не совпала")
            os.replace(tmp,target)
        finally:
            Path(tmp).unlink(missing_ok=True)

    print("Локальная диктовка Pixs (русский и другие языки).")
    print("1. Установи parec (pulseaudio / pipewire-pulse, утилиты PulseAudio).")
    print("2. Установи whisper-cli из https://github.com/ggml-org/whisper.cpp")
    print("3. Многоязычная модель: https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin")
    print(f"   Сохрани её в {model_path()}")
    print("   Можно указать PIXS_WHISPER_CLI и PIXS_WHISPER_MODEL.")
    try: dependencies()
    except RuntimeError as e: print(e); return 1
    print("Готово. Включи голос в настройках Пикса.")
    return 0

if __name__=="__main__":
    if sys.argv[1:]==["listen"]: record()
    elif sys.argv[1:] in (["setup"],["setup","--download"]): sys.exit(setup("--download" in sys.argv))
    else: sys.exit("Usage: voice.py listen|setup")
