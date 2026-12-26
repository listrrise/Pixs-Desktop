#!/usr/bin/env python3
"""Pixs 1.10.1. Local speech recognition and optional ChatGPT integration."""
import voice_gpu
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

RATE = 16000
FRAME = 3200  # 100 ms of signed 16-bit mono PCM
MAX_FRAMES = 150
SILENCE = 8

RELEASE = "1.4.8"  # last published voice runtime
MODEL_URL = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"
MODEL_SHA = "55356645c2b361a969dfd0ef2c5a50d530afd8d5"

def data_root():
    return Path(os.environ.get("XDG_DATA_HOME") or Path.home()/".local/share")/"pixs-desktop"

def model_path():
    return Path(os.environ.get("PIXS_WHISPER_MODEL") or data_root()/"voice/ggml-small.bin").expanduser()

def executable(path):
    return bool(path and Path(path).is_file() and os.access(path,os.X_OK))

def find_cli():
    override=os.environ.get("PIXS_WHISPER_CLI")
    if override:
        resolved=shutil.which(override)
        if not executable(resolved): raise RuntimeError("PIXS_WHISPER_CLI: файл не найден или не исполняется")
        return resolved
    return next(candidates(),None)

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
    if target.is_file():
        if os.environ.get("PIXS_WHISPER_MODEL"):return
        progress("Проверяю модель Whisper…")
        digest=hashlib.sha1()
        with target.open("rb") as file:
            for chunk in iter(lambda:file.read(1024*1024),b""):
                check_stop(stop)
                digest.update(chunk)
        if digest.hexdigest()==MODEL_SHA:return
        progress("Повреждённая модель. Скачиваю заново…")
    if os.environ.get("PIXS_WHISPER_MODEL"):
        raise RuntimeError("Модель из PIXS_WHISPER_MODEL не найдена")
    progress("Скачиваю модель (~466 МиБ)…")
    download(MODEL_URL,target,MODEL_SHA,"sha1",510*1024*1024,stop,progress,"Модель")

# Setup uses synthetic audio, without opening the microphone.
VERSION = "1.10.1"
SOURCE_TAG = "v1.8.4"
SOURCE_COMMIT = "9386f239401074690479731c1e41683fbbeac557"

def portable():
    return data_root()/"voice"/"cpu-x64-1.8.4-r1"/"whisper-cli"

def candidates():
    seen=set()
    root=data_root()
    for path in (portable(),Path("/usr/bin/whisper-cli"),Path("/usr/local/bin/whisper-cli"),
                 root/"voice-bin/whisper-cli",root/"voice"/RELEASE/"whisper-cli",
                 root/"voice"/"1.4.7"/"whisper-cli"):
        if executable(path) and path.resolve() not in seen:
            seen.add(path.resolve())
            yield str(path)

class IllegalInstruction(RuntimeError):
    def __init__(self):
        super().__init__("Whisper получил SIGILL (-4). Нужна другая сборка.")

def run_step(args,work,stop,message,timeout,env):
    check_stop(stop)
    with tempfile.TemporaryFile(dir=work) as log:
        proc=subprocess.Popen([str(a) for a in args],cwd=work,env=env,start_new_session=True,
                              stdin=subprocess.DEVNULL,stdout=log,stderr=subprocess.STDOUT)
        try:
            end=time.monotonic()+timeout
            while proc.poll() is None:
                if stop.wait(.15):raise Cancelled()
                if time.monotonic()>end:raise RuntimeError(message+" Превышено время ожидания.")
            check_stop(stop)
            if proc.returncode:
                log.seek(0)
                # Do not log Git URLs, credentials or arbitrary build output.
                info=log.read(500000).lower()
                if b"no space left" in info:raise RuntimeError("Не хватает места на диске.")
                if b"killed signal" in info:raise RuntimeError("Сборка остановлена. Освободи оперативную память.")
                raise RuntimeError(f"{message} Код {proc.returncode}.")
        finally:
            if proc.poll() is None:
                try:os.killpg(proc.pid,signal.SIGKILL)
                except ProcessLookupError:pass
                proc.wait()

TOOL_HASHES={
    ("cmake","3.31.6"):"1c8b05df0602365da91ee6a3336fe57525b137706c4ab5675498f662ae1dbcec",
    ("ninja","1.11.1.4"):"096487995473320de7f65d622c3f1d16c3ad174797602218ca8c967f51ec38a0",
}

def build_tool(name,version,work,stop,progress):
    # Extract only the required tools and data in a temporary directory.
    # No system installation, no pip or wheel setup code.
    import zipfile
    check_stop(stop)
    progress("Скачиваю "+name+" для сборки…")
    with urllib.request.urlopen(f"https://pypi.org/pypi/{name}/{version}/json",timeout=15) as resp:
        metadata=json.loads(resp.read(2*1024*1024))
    expected=TOOL_HASHES[name,version]
    asset=next((x for x in metadata["urls"] if x["filename"].startswith(name+"-"+version+"-")
                and "manylinux" in x["filename"] and "x86_64" in x["filename"]
                and x["filename"].endswith(".whl") and not x.get("yanked") and x["digests"]["sha256"]==expected),None)
    if not asset or not asset["url"].startswith("https://files.pythonhosted.org/"):
        raise RuntimeError(f"Установи {name} через pacman.")
    dest=work/("tool-"+name)
    wheel=work/(name+".whl")
    download(asset["url"],wheel,expected,"sha256",55*1024**2,stop,progress,name,asset["size"])
    prefix=name+"/data/"
    with zipfile.ZipFile(wheel) as z:
        if sum(i.file_size for i in z.infolist())>300*1024**2:raise RuntimeError("Архив сборщика слишком большой")
        for item in z.infolist():
            check_stop(stop)
            if item.is_dir():continue
            if item.filename.startswith(prefix):
                rel=Path(item.filename[len(prefix):])
            elif name=="ninja" and item.filename.endswith(".data/scripts/ninja"):
                rel=Path("bin/ninja")
            else:continue
            if rel.is_absolute() or ".." in rel.parts:raise RuntimeError("Неверный путь в архиве")
            if rel!=Path("bin")/name and rel.parts[:1]!=("share",):continue
            target=dest/rel
            target.parent.mkdir(parents=True,exist_ok=True)
            with z.open(item) as src,target.open("xb") as out:shutil.copyfileobj(src,out)
    binary=dest/"bin"/name
    if not binary.is_file():raise RuntimeError(f"Не найден {name}. Установи через pacman.")
    binary.chmod(0o700)
    return str(binary)

def build_cpu(model,stop,progress):
    return build_engine(model,stop,progress,False)

def build_engine(model,stop,progress,gpu):
    if platform.machine().lower() not in ("x86_64","amd64"):
        raise RuntimeError("Нужен системный whisper-cli для этой архитектуры.")
    if not all(shutil.which(x) for x in ("git","gcc","g++")):
        raise RuntimeError("Для сборки нужны пакеты git и gcc.")
    target=voice_gpu.binary(data_root()) if gpu else portable()
    if gpu and (not shutil.which("glslc") or not Path("/usr/include/vulkan/vulkan.hpp").is_file()
                or not Path("/usr/lib/libvulkan.so").is_file()):
        raise RuntimeError("Нужны shaderc, vulkan-headers и vulkan-icd-loader.")
    target.parent.mkdir(parents=True,exist_ok=True)
    env=os.environ.copy()
    for key in ("CFLAGS","CXXFLAGS","CPPFLAGS","LDFLAGS","CMAKE_GENERATOR","CMAKE_TOOLCHAIN_FILE","CMAKE_PREFIX_PATH","CMAKE_BUILD_PARALLEL_LEVEL","MAKEFLAGS","GIT_DIR","GIT_WORK_TREE"):
        env.pop(key,None)
    env.update(GIT_TERMINAL_PROMPT="0",CC="gcc",CXX="g++",LC_ALL="C")
    with tempfile.TemporaryDirectory(prefix=".build-",dir=target.parent) as tmp:
        work=Path(tmp)
        cmake=shutil.which("cmake") or build_tool("cmake","3.31.6",work,stop,progress)
        make=shutil.which("make")
        generator=["-G","Unix Makefiles"] if make else ["-G","Ninja","-DCMAKE_MAKE_PROGRAM="+
            (shutil.which("ninja") or build_tool("ninja","1.11.1.4",work,stop,progress))]
        if not make:
            env["PATH"]=str(Path(generator[-1].split("=",1)[1]).parent)+os.pathsep+env["PATH"]
        progress("Скачиваю whisper.cpp "+SOURCE_TAG+"…")
        src=work/"src"
        run_step(["git","-c","advice.detachedHead=false","clone","--depth=1","--branch",SOURCE_TAG,
                  "https://github.com/ggml-org/whisper.cpp.git",src],work,stop,
                 "Не удалось скачать Whisper с GitHub.",240,env)
        rev=subprocess.check_output(["git","-C",str(src),"rev-parse","HEAD"],env=env,timeout=10,
                                    stdin=subprocess.DEVNULL,stderr=subprocess.DEVNULL).decode().strip()
        if rev!=SOURCE_COMMIT:raise RuntimeError("Версия исходников Whisper не совпала. Установка отменена.")
        flags=["-DGGML_"+k+"=OFF" for k in ("NATIVE","SSE42","AVX","AVX2","BMI2","FMA","F16C",
                "AVX512","AVX_VNNI","LLAMAFILE","OPENMP","CPU_REPACK","CPU_ALL_VARIANTS","BLAS","CUDA")]
        flags.append("-DGGML_VULKAN="+("ON" if gpu else "OFF"))
        if gpu:
            shutil.copyfile(Path(__file__).resolve().parent/"src/voice_vk.cpp",src/"pixs-voice-vk.cpp")
            with (src/"CMakeLists.txt").open("a") as out:
                out.write("""
add_executable(pixs-voice-vk pixs-voice-vk.cpp)
target_compile_features(pixs-voice-vk PRIVATE cxx_std_17)
target_link_libraries(pixs-voice-vk PRIVATE whisper)
set_target_properties(pixs-voice-vk PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
""")
        name=target.name
        progress("Настраиваю Whisper для Vulkan…" if gpu else "Настраиваю Whisper для базового x86-64…")
        run_step([cmake,"-S",src,"-B","build",*generator,"-DCMAKE_BUILD_TYPE=Release",
                  "-DCMAKE_C_FLAGS=-march=x86-64 -mtune=generic","-DCMAKE_CXX_FLAGS=-march=x86-64 -mtune=generic",
                  "-DBUILD_SHARED_LIBS=OFF","-DWHISPER_BUILD_TESTS=OFF","-DWHISPER_BUILD_SERVER=OFF",
                  "-DWHISPER_BUILD_EXAMPLES="+("OFF" if gpu else "ON"),*flags],work,stop,"Ошибка настройки CMake.",150,env)
        progress("Собираю Whisper и шейдеры Vulkan…" if gpu else "Собираю Whisper для CPU…")
        run_step([cmake,"--build","build","--target",name,"--parallel","2"],
                 work,stop,"Не удалось собрать "+name+".",2700,env)
        binary=work/"build/bin"/name
        progress("Проверяю новый движок и модель без микрофона…")
        if gpu:gpu_check(binary,model,stop,progress)
        else:probe(binary,model,stop)
        check_stop(stop)
        shutil.copyfile(src/"LICENSE",work/"LICENSE")
        os.replace(work/"LICENSE",target.parent/"LICENSE")
        os.replace(binary,target)
        return str(target)

def probe(cli,model,stop):
    # Use the same WAV, encoder, decoder and text output as real dictation.
    audio=array.array("h",(int(6000*math.sin(2*math.pi*(200+90*i/RATE)*i/RATE))
                            for i in range(2*RATE))).tobytes()
    transcribe(cli,model,audio,stop,probe_only=True)

def compatible(model,stop,progress,skip=None,build=True,repair=False):
    if os.environ.get("PIXS_WHISPER_CLI"):
        cli=find_cli()
        try:probe(cli,model,stop)
        except IllegalInstruction:
            raise RuntimeError("SIGILL. Убери PIXS_WHISPER_CLI и повтори установку.") from None
        return cli
    failures=[]
    for cli in candidates():
        check_stop(stop)
        if skip and Path(cli).resolve()==Path(skip).resolve():continue
        # The old bundled binary can survive a short probe yet fail on actual speech.
        if repair and Path(cli)!=portable() and Path(cli).is_relative_to(data_root()/"voice"):continue
        progress("Проверяю "+str(Path(cli).parent.name)+"/whisper-cli…")
        try:probe(cli,model,stop)
        except (RuntimeError,OSError) as exc:
            failures.append(str(exc))
            progress(str(exc)[:105])
            continue
        return cli
    if not build:raise RuntimeError((failures[-1] if failures else "Нет движка.")+" Запусти pixs voice-setup --download.")
    check_stop(stop)
    return build_cpu(model,stop,progress)

def prepare(stop,progress):
    recorder=recorder_command()
    check_stop(stop)
    model=model_path()
    cli=find_cli()
    if not cli or not model.is_file():prepare_model(stop,progress)
    if not cli:cli=compatible(model,stop,progress)
    check_stop(stop)
    return cli,recorder,model

def emit(kind, value=""):
    try:
        print(kind + (" "+value.encode("utf-8").hex() if value else ""), flush=True)
    except BrokenPipeError:
        pass

class Segmenter:
    """Bounded RAM-only segmentation; retain 400 ms of onset context."""
    def __init__(self):
        self.noise = 80.
        self.level = 0
        self.pre = collections.deque(maxlen=4)
        self.frames = []
        self.quiet = 0
        self.voiced = 0

    def feed(self, frame):
        samples = array.array("h", frame)
        if sys.byteorder != "little":
            samples.byteswap()
        rms = math.sqrt(sum(x*x for x in samples)/max(1,len(samples)))
        self.level=min(100, round(100*math.sqrt(rms/4600)))
        threshold=max(115,min(860,self.noise*2.7))
        loud=rms >= threshold*(0.64 if self.frames else 1.)
        if not self.frames and not loud:
            self.noise=self.noise*.93+rms*.07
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

def transcribe(cli,model,pcm,stop,probe_only=False):
    """Bounded local inference. Keep subprocess output out of saved logs."""
    runtime=os.environ.get("XDG_RUNTIME_DIR")
    lang=os.environ.get("PIXS_WHISPER_LANG","ru")
    if not re.fullmatch(r"[a-z]{2,3}|auto",lang):lang="ru"
    with tempfile.TemporaryDirectory(prefix="pixs-voice-",dir=runtime or None) as tmp:
        path=Path(tmp)/"speech.wav"
        prefix=Path(tmp)/"result"
        # Short wake phrases need enough context, even with no pre-roll.
        peak=max(map(abs,array.array("h",pcm)),default=0)
        if not peak:return ""
        if peak<12000:
            gain=min(4.,12000/peak)
            pcm=array.array("h",(int(s*gain) for s in array.array("h",pcm))).tobytes()
        with wave.open(str(path),"wb") as w:
            w.setnchannels(1);w.setsampwidth(2);w.setframerate(RATE)
            w.writeframes(pcm.ljust(FRAME*15,b"\0"))
        args=[str(cli),"-m",str(model),"-f",str(path),"-l",lang,"-bs","3","-bo","3","-nt","-otxt","-of",str(prefix)]
        target=prefix.with_suffix(".txt")
        for attempt in range(2):
            check_stop(stop)
            target.unlink(missing_ok=True)
            with tempfile.TemporaryFile(dir=tmp) as err,tempfile.TemporaryFile(dir=tmp) as out:
                p=subprocess.Popen(args+([] if attempt==0 else ["-ng"]),stdin=subprocess.DEVNULL,stdout=out,stderr=err)
                try:
                    deadline=time.monotonic()+60
                    while p.poll() is None:
                        if stop.wait(.05):raise Cancelled()
                        if time.monotonic()>deadline:raise RuntimeError("Whisper не ответил за 60 с. Попробуй модель поменьше.")
                    err.seek(0);report=err.read(64000).decode(errors="replace").lower()
                    check_stop(stop)
                    if p.returncode:
                        if p.returncode==-signal.SIGILL and attempt==1:
                            raise IllegalInstruction()
                        if attempt==0 and (p.returncode<0 or any(k in report for k in ("vulkan","gpu","cuda","opencl"))):
                            continue
                        if "model" in report and ("failed to load" in report or "invalid model" in report):
                            raise RuntimeError("Whisper не загрузил модель. Проверь файл ggml-small.bin.")
                        if "shared libraries" in report:raise RuntimeError("Whisper не нашёл библиотеку. Проверь whisper-cli --help.")
                        raise RuntimeError(f"Ошибка Whisper ({p.returncode}). Проверь whisper-cli и модель.")
                    if probe_only:
                        if not target.is_file():
                            raise RuntimeError("Whisper не создал тестовый файл распознавания.")
                        return ""
                    out.seek(0)
                    value=target.read_text(encoding="utf-8",errors="replace") if target.is_file() else out.read(8192).decode(errors="replace")
                    return clean_text(value)
                finally:terminate(p)

def clean_text(value):
    value=" ".join(value.split()).strip()
    if re.fullmatch(r"(?:\[[^\]]+\]|\([^()]+\)|[. …!?-]+)*",value):return ""
    if len(value)>600 or len(value.encode())>1200:raise RuntimeError("Слишком длинная фраза. Раздели её на две.")
    return value

def record():
    import voice_chat
    stop = threading.Event()
    work = queue.Queue(maxsize=2)
    gpu = None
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
        progress=lambda msg:emit("SETUP",msg)
        if os.environ.get("PIXS_WHISPER_CLI"):
            cli, recorder, model = prepare(stop,progress)
        else:
            recorder=recorder_command()
            prepare_model(stop,progress)
            model=model_path()
            binary=voice_gpu.binary(data_root())
            cli=None
            if executable(binary) and os.getenv("PIXS_VOICE_BACKEND")!="cpu":
                progress("Прогреваю Whisper на GPU…")
                try:gpu=voice_gpu.Worker(binary,model,lambda:check_stop(stop))
                except (RuntimeError,OSError) as exc:progress(str(exc)[:85]+" Переход на CPU.")
            if gpu is None:cli=compatible(model,stop,progress,repair=True)
        if stop.is_set(): return
        if os.environ.get("PIXS_VOICE_CHATGPT")=="1":
            try:link=voice_chat.Link(stop,emit)
            except (OSError,RuntimeError) as e:emit("NOTICE",str(e))
        capture = subprocess.Popen(recorder,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
        def recognize():
            nonlocal cli,gpu
            repaired=False
            while not stop.is_set():
                try: pcm,route=work.get(timeout=.1)
                except queue.Empty: continue
                try:
                    emit("NOTICE","GPU · Распознаю…" if gpu else "CPU · Распознаю…")
                    try:
                        if gpu:
                            try:
                                raw=gpu.infer(pcm)
                                check_stop(stop)
                            except (OSError,RuntimeError) as exc:
                                gpu.close()
                                gpu=None
                                check_stop(stop)
                                emit("NOTICE","Сбой GPU. Повторяю на CPU…")
                                try:cli=compatible(model,stop,progress,repair=True)
                                except Cancelled:raise
                                except Exception as err:
                                    emit("ERROR",str(err)[:185])
                                    stop.set()
                                    return
                                value=transcribe(cli,model,pcm,stop)
                            else:value=clean_text(raw)
                        else:value=transcribe(cli,model,pcm,stop)
                    except IllegalInstruction:
                        if repaired or os.environ.get("PIXS_WHISPER_CLI"):raise
                        repaired=True
                        progress("SIGILL. Подбираю другой движок…")
                        try:cli=compatible(model,stop,progress,skip=cli,repair=True)
                        except Cancelled:raise
                        except Exception as exc:
                            emit("ERROR",str(exc)[:185])
                            stop.set()
                            return
                        check_stop(stop)
                        value=transcribe(cli,model,pcm,stop)
                    if stop.is_set():return
                    if not value:
                        emit("NOTICE","Речь не разобрана. Слушаю дальше…")
                    elif not link:
                        emit("TEXT",value)
                        emit("NOTICE","Текст в черновике. Слушаю…")
                    elif not link.request(value,route=route):
                        emit("TEXT",value)
                except Cancelled:return
                except IllegalInstruction as e:
                    emit("ERROR",str(e))
                    stop.set()
                    return
                except Exception as e:
                    if not stop.is_set():emit("NOTICE",str(e)[:185]+" Слушаю дальше.")
        worker=threading.Thread(target=recognize)
        worker.start()
        import select
        segmenter=Segmenter()
        buffer=bytearray()
        route=None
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
                emit("LISTENING")
                emit("NOTICE","GPU · "+gpu.device[:50]+" · Слушаю…" if gpu else "CPU · Слушаю…")
                first=False
            buffer.extend(data)
            while len(buffer)>=FRAME:
                if link and link.speaking():
                    if segmenter.level:emit("LEVEL","0")
                    segmenter=Segmenter();del buffer[:FRAME];continue
                if link and not segmenter.frames:route=link.route()
                piece=segmenter.feed(bytes(buffer[:FRAME]));del buffer[:FRAME]
                emit("LEVEL",str(segmenter.level))
                if piece:
                    try: work.put_nowait((piece,route))
                    except queue.Full: emit("NOTICE","Распознавание не успевает, фраза пропущена")
    except Exception as e:
        if not stop.is_set(): emit("ERROR",str(e)[:250])
    finally:
        stop.set()
        if link:link.close()
        terminate(capture)
        if worker: worker.join()
        if gpu:gpu.close()

def gpu_check(binary,model,stop,progress):
    worker=voice_gpu.Worker(binary,model,lambda:check_stop(stop))
    try:
        start=time.monotonic()
        pcm=array.array("h",(int(6000*math.sin(2*math.pi*(200+90*i/RATE)*i/RATE))
                            for i in range(2*RATE))).tobytes()
        worker.infer(pcm)
        progress(f"Whisper GPU: {worker.device} · тест 2 с за {time.monotonic()-start:.2f} с")
    finally:worker.close()

def setup(download=False,gpu=False):
    progress=lambda msg:print(msg,flush=True)
    stop=threading.Event()
    try:
        if os.geteuid()==0:raise RuntimeError("Запускай от своего пользователя, без sudo.")
        recorder_command()
        if download:prepare_model(stop,progress)
        model=model_path()
        if not model.is_file():raise RuntimeError("Нет модели. Запусти pixs voice-setup --download.")
        binary=voice_gpu.binary(data_root())
        if gpu:
            if executable(binary):gpu_check(binary,model,stop,progress)
            else:build_engine(model,stop,progress,True)
        elif not download and executable(binary) and os.getenv("PIXS_VOICE_BACKEND")!="cpu" and not os.getenv("PIXS_WHISPER_CLI"):
            gpu_check(binary,model,stop,progress)
        else:
            cli=compatible(model,stop,progress,build=download,repair=True)
            print("Тест без микрофона пройден.",cli)
    except Exception as e:
        print("Ошибка:",str(e),file=sys.stderr)
        return 1
    print("Готово. Для смены движка выключи и снова включи микрофон в Пиксе.")
    return 0

if __name__=="__main__":
    if sys.argv[1:]==["listen"]: record()
    elif sys.argv[1:] in (["setup"],["setup","--download"]):sys.exit(setup("--download" in sys.argv))
    elif sys.argv[1:]==["gpu-setup"]:sys.exit(setup(True,True))
    else:sys.exit("voice.py listen | setup [--download] | gpu-setup")
