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

if __name__=="__main__":unittest.main()
