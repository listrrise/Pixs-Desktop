"""Small fake worker for exercising the pipe, cancellation and CPU recovery."""
import os
import struct
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch
import voice
import voice_gpu

FAKE = """
import struct,sys
def send(s):
    b=s.encode()
    sys.stdout.buffer.write(struct.pack('<I',len(b))+b)
    sys.stdout.buffer.flush()
send("Vulkan0 Test GPU")
i=0
while True:
    header=sys.stdin.buffer.read(4)
    if not header: break
    n,=struct.unpack('<I',header)
    assert len(sys.stdin.buffer.read(n))==n
    i+=1
    send('Привет '+str(i))
"""

class GPU(unittest.TestCase):
    def setUp(self):
        tmp=tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root=Path(tmp.name)
        self.stop=threading.Event()
    def exe(self,source):
        p=self.root/'test-worker'
        p.write_text('#!'+sys.executable+'\n'+source)
        p.chmod(0o700)
        return p
    def worker(self,source=FAKE):
        w=voice_gpu.Worker(self.exe(source),self.root/'model',lambda:voice.check_stop(self.stop))
        self.addCleanup(w.close)
        return w
    def test_persistent(self):
        w=self.worker()
        self.assertIn("Vulkan",w.device)
        self.assertEqual(w.infer(bytes(480000)),'Привет 2')
        self.assertEqual(w.infer(bytes(32000)),'Привет 3')
        with self.assertRaises(ValueError):w.infer(bytes(480002))
        self.stop.set()
        with self.assertRaises(voice.Cancelled):w.infer(bytes(32000))
    def test_bad_device(self):
        with self.assertRaises(RuntimeError):self.worker(FAKE.replace('Vulkan0','CPU'))
        with self.assertRaises(RuntimeError):self.worker('raise SystemExit(10)')
    def test_failed_runtime(self):
        w=self.worker(FAKE.replace('i+=1','i+=1\n    if i==2:sys.exit(15)'))
        with self.assertRaises(RuntimeError):w.infer(bytes(32000))
    def test_skip_old(self):
        with patch.dict(os.environ,{'XDG_DATA_HOME':str(self.root),'PIXS_WHISPER_CLI':''}):
            old=voice.data_root()/'voice/1.4.8/whisper-cli'
            with patch.object(voice,'candidates',return_value=[old]),patch.object(voice,'build_cpu',return_value='new') as b:
                self.assertEqual(voice.compatible('model',self.stop,lambda _:None,repair=True),'new')
                b.assert_called_once()
    def test_filter(self):
        self.assertEqual(voice.clean_text(' [шум] '),'')
        self.assertEqual(voice.clean_text('  Пикс,  привет  '),'Пикс, привет')
