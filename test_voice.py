import os
import hashlib
import io
import threading
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import voice

def frame(value):
    return struct.pack("<1600h",*([value]*1600))

class VoiceTest(unittest.TestCase):
    def test_silence_no_phrase(self):
        seg=voice.Segmenter()
        self.assertTrue(all(seg.feed(frame(0)) is None for _ in range(50)))
    def test_phrase_and_pause(self):
        seg=voice.Segmenter()
        for v in [0,0,1000,1000,1000]+[0]*7:
            self.assertIsNone(seg.feed(frame(v)))
        self.assertEqual(len(seg.feed(frame(0))),13*voice.FRAME)
    def test_short_noise_ignored(self):
        seg=voice.Segmenter()
        self.assertTrue(all(seg.feed(frame(v)) is None for v in [1000,1000]+[0]*8))
    def test_long_phrase_bounded(self):
        seg=voice.Segmenter()
        result=None
        for _ in range(voice.MAX_FRAMES):
            result=seg.feed(frame(1000))
        self.assertEqual(len(result),voice.FRAME*voice.MAX_FRAMES)
    def test_missing_model(self):
        with patch.object(voice,"model_path",return_value=Path("/nonexistent/pixs-model")),patch.object(voice.shutil,"which",return_value="/bin/false"):
            with self.assertRaises(RuntimeError):voice.dependencies()
    def test_download_verified_and_atomic(self):
        class Response(io.BytesIO):
            headers={"Content-Length":"5"}
        with tempfile.TemporaryDirectory() as tmp:
            dst=Path(tmp)/"asset"
            with patch.object(voice.urllib.request,"urlopen",return_value=Response(b"hello")):
                voice.download("https://example.invalid",dst,hashlib.sha256(b"hello").hexdigest(),"sha256",10,threading.Event(),lambda _:None,"test",5)
            self.assertEqual(dst.read_bytes(),b"hello")
            with patch.object(voice.urllib.request,"urlopen",return_value=Response(b"wrong")):
                with self.assertRaises(RuntimeError):
                    voice.download("https://example.invalid",dst,hashlib.sha256(b"hello").hexdigest(),"sha256",10,threading.Event(),lambda _:None,"test",5)
            self.assertEqual(dst.read_bytes(),b"hello")
            self.assertEqual(list(Path(tmp).iterdir()),[dst])

    def test_download_cancelled(self):
        class Response(io.BytesIO):
            headers={"Content-Length":"5"}
        stop=threading.Event()
        with tempfile.TemporaryDirectory() as tmp:
            dst=Path(tmp)/"asset"
            with patch.object(voice.urllib.request,"urlopen",return_value=Response(b"hello")):
                with self.assertRaises(voice.Cancelled):
                    voice.download("https://example.invalid",dst,hashlib.sha256(b"hello").hexdigest(),"sha256",10,stop,lambda _:stop.set(),"test",5)
            self.assertFalse(dst.exists())
            self.assertEqual(list(Path(tmp).iterdir()),[])

    def test_prepare_cached_no_download(self):
        with patch.object(voice,"find_cli",return_value="/bin/false"),patch.object(voice,"model_path",return_value=Path("/bin/false")),patch.object(voice,"recorder_command",return_value=["fake"]),patch.object(voice.urllib.request,"urlopen") as network:
            self.assertEqual(voice.prepare(threading.Event(),lambda _:None),("/bin/false",["fake"],Path("/bin/false")))
            network.assert_not_called()

    def test_recorder_fallback(self):
        with patch.object(voice.shutil,"which",side_effect=lambda name: "/usr/bin/pw-record" if name=="pw-record" else None):
            args=voice.recorder_command()
            self.assertEqual(args[0],"/usr/bin/pw-record")
            self.assertIn("--raw",args)
            self.assertEqual(args[-1],"-")

    def test_parent_eof_stops_recording(self):
        # Fake recorder emits silence until stopped; no real microphone.
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            recorder=root/"parec"
            recorder.write_text("#!"+sys.executable+"\nimport sys,time\nwhile True:\n sys.stdout.buffer.write(bytes(3200));sys.stdout.flush();time.sleep(.03)\n")
            recorder.chmod(0o700)
            model=root/"model.bin";model.touch()
            env=dict(os.environ,PATH=str(root)+os.pathsep+os.environ.get("PATH",""),PIXS_WHISPER_MODEL=str(model),PIXS_WHISPER_CLI="/bin/false")
            p=subprocess.Popen([sys.executable,str(Path(voice.__file__)),"listen"],env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
            try:
                import select
                self.assertTrue(select.select([p.stdout],[],[],5)[0])
                self.assertEqual(p.stdout.readline().strip(),b"LISTENING")
                p.stdin.close()
                self.assertEqual(p.wait(timeout=5),0)
            finally:
                if p.poll() is None:p.kill();p.wait()
                p.stdout.close()


class SpeechPipeline(unittest.TestCase):
    def test_quiet_voice_and_level(self):
        s=voice.Segmenter()
        for _ in range(24): self.assertIsNone(s.feed(frame(24)))
        for _ in range(4):self.assertIsNone(s.feed(frame(185)))
        self.assertGreater(s.level,0)
        for _ in range(8):piece=s.feed(frame(20))
        self.assertTrue(piece)

    def test_fallback_cpu_and_short_russian(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);cli=root/"whisper-cli"
            cli.write_text("#!"+sys.executable+"\n"+"""
import sys,wave
from pathlib import Path
if "-ng" not in sys.argv:
    print("Vulkan failed",file=sys.stderr)
    sys.exit(1)
assert sys.argv[sys.argv.index("-l")+1]=="ru"
with wave.open(sys.argv[sys.argv.index("-f")+1],"rb") as wav:
    assert wav.getframerate()==16000 and wav.getnframes()>=24000
print("Пикс, привет!")
""")
            cli.chmod(0o700)
            with patch.dict(os.environ,{"XDG_RUNTIME_DIR":tmp,"PIXS_WHISPER_LANG":"ru"}):
                result=voice.transcribe(cli,root/"fake.bin",frame(255)*4,threading.Event())
            self.assertEqual(result,"Пикс, привет!")
            self.assertEqual(list(root.iterdir()),[cli])

    def test_nonfatal_recognizer_error(self):
        import time,select
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);cli=root/"whisper-cli";recorder=root/"parec"
            recorder.write_text("#!"+sys.executable+"\n"+"""
import sys,time,struct
for level in ([900]*5+[0]*9)*2:
    sys.stdout.buffer.write(struct.pack("<1600h",*([level]*1600)))
    sys.stdout.flush()
    time.sleep(.015)
time.sleep(10)
""")
            cli.write_text("#!"+sys.executable+"\n"+"""
import sys
from pathlib import Path
once=Path(__file__).with_suffix('.marker')
if not once.exists():
    once.touch()
    sys.exit(2)
Path(sys.argv[sys.argv.index('-of')+1]+'.txt').write_text('вторая попытка')
""")
            for p in (cli,recorder):p.chmod(0o700)
            env=dict(os.environ,PATH=tmp+os.pathsep+os.environ.get("PATH",""),PIXS_WHISPER_MODEL=str(cli),
                     PIXS_WHISPER_CLI=str(cli),PIXS_VOICE_CHATGPT="0",XDG_RUNTIME_DIR=tmp)
            proc=subprocess.Popen([sys.executable,"-B",voice.__file__,"listen"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,env=env,bufsize=0)
            try:
                events=[];deadline=time.monotonic()+6
                while time.monotonic()<deadline:
                    if not select.select([proc.stdout],[],[],.15)[0]:continue
                    line=proc.stdout.readline().decode().strip()
                    if not line:break
                    kind,_,data=line.partition(" ")
                    events.append((kind,bytes.fromhex(data).decode()))
                    if kind=="TEXT":break
                self.assertIn(("TEXT","вторая попытка"),events)
                self.assertTrue(any("Ошибка Whisper" in text for _,text in events))
                self.assertFalse(any(k=="ERROR" for k,_ in events))
                self.assertIsNone(proc.poll())
            finally:
                proc.stdin.close()
                try:proc.wait(timeout=3)
                except subprocess.TimeoutExpired:proc.kill();proc.wait()
                proc.stdout.close()
if __name__=="__main__":unittest.main()
