import os
import socket
import tempfile
import threading
import time
import json
import unittest
from unittest.mock import patch,Mock
import voice_chat

class TestVoiceChat(unittest.TestCase):
    def test_native_wait_and_reconnect(self):
        import voice_native
        first,second=Mock(),Mock()
        first.connect.side_effect=FileNotFoundError
        second.makefile.return_value=[b'{"op":"connected"}\n']
        with patch.object(voice_native,"socket_path",return_value="/test/voice.sock"), \
                patch.object(voice_native.socket,"socket",side_effect=[first,second]), \
                patch.object(voice_native.select,"select",return_value=([],[],[])), \
                patch.object(voice_native.threading,"Thread"), patch.object(voice_native,"send") as send:
            voice_native.main()
            first.close.assert_called_once()
            second.connect.assert_called_once_with("/test/voice.sock")
            send.assert_called_once_with({"op":"connected"})
            second.close.assert_called_once()
    def test_native_messaging_roundtrip(self):
        import subprocess,sys,struct,select
        from pathlib import Path
        stop=threading.Event()
        events=[]
        with tempfile.TemporaryDirectory() as runtime,patch.dict(os.environ,{"XDG_RUNTIME_DIR":runtime}):
            try:link=voice_chat.Link(stop,lambda *args:events.append(args))
            except PermissionError:self.skipTest("Unix sockets disabled in this sandbox")
            try:
                with subprocess.Popen([sys.executable,str(Path(__file__).with_name("voice_native.py"))],
                                      stdin=subprocess.PIPE,stdout=subprocess.PIPE,bufsize=0) as proc:
                    def frame():
                        self.assertTrue(select.select([proc.stdout],[],[],4)[0])
                        size=struct.unpack("<I",proc.stdout.read(4))[0]
                        return json.loads(proc.stdout.read(size))
                    try:
                        self.assertEqual(frame()["op"],"connected")
                        self.assertTrue(link.request("Пикс, тест"))
                        msg=frame()
                        self.assertEqual(msg["text"],"тест")
                        for op in ["sent","reply","finished"]:
                            payload=json.dumps({"op":op,"id":msg["id"],"text":"Привет"}).encode()
                            proc.stdin.write(struct.pack("<I",len(payload))+payload)
                        for _ in range(150):
                            if ("ANSWER","Привет") in events:break
                            time.sleep(.01)
                        self.assertIn(("ANSWER","Привет"),events)
                    finally:
                        proc.stdin.close()
                        try:proc.wait(timeout=3)
                        except subprocess.TimeoutExpired:proc.kill();raise
            finally:stop.set();link.close()

    def test_wake(self):
        for phrase in ("Пикс, открой браузер","эй, Пикс: открой браузер","PIX, открой браузер"):
            self.assertEqual(voice_chat.wake(phrase),"открой браузер")
        for phrase in ("это пикс","пиксель","открой браузер",""):
            self.assertIsNone(voice_chat.wake(phrase))
        self.assertEqual(voice_chat.wake("Пикс!"),"")
    def test_link_protocol_without_socket(self):
        link=voice_chat.Link.__new__(voice_chat.Link)
        link.lock=threading.Lock();link.client=Mock();link.pending=None;link.phase="";link.auto=False;link.cooldown=0;link.deadline=0
        events=[];link.emit=lambda *args:events.append(args)
        self.assertFalse(link.request("фоновые разговоры"))
        self.assertTrue(link.request("Пикс, привет"))
        msg=json.loads(link.client.sendall.call_args.args[0])
        self.assertEqual(msg["text"],"привет")
        link.incoming({"id":"wrong","op":"reply","text":"wrong"})
        self.assertFalse(any(x[0]=="ANSWER" for x in events))
        link.incoming({"id":msg["id"],"op":"sent"})
        link.incoming({"id":msg["id"],"op":"reply","text":"Привет!"})
        link.incoming({"id":msg["id"],"op":"finished"})
        self.assertIn(("ANSWER","Привет!"),events)
        self.assertEqual(link.client.sendall.call_count,1)

    def test_manual_and_direct_mode(self):
        link=voice_chat.Link.__new__(voice_chat.Link)
        link.lock=threading.Lock();link.client=Mock();link.pending=None;link.phase="";link.auto=False;link.cooldown=0;link.deadline=0
        events=[];link.emit=lambda *args:events.append(args)
        self.assertFalse(link.request("обычная фраза"))
        self.assertTrue(link.request("черновик",manual=True))
        self.assertEqual(json.loads(link.client.sendall.call_args.args[0])["text"],"черновик")
        link.pending=None;link.cooldown=0
        link.mode(True)
        self.assertTrue(link.request("привет"))
        self.assertEqual(json.loads(link.client.sendall.call_args.args[0])["text"],"привет")
        link.pending=None;link.client=None
        link.mode(True)
        self.assertFalse(link.auto)
        self.assertFalse(link.request("не отправлять"))

    def test_link(self):
        events=[];stop=threading.Event()
        with tempfile.TemporaryDirectory() as runtime,patch.dict(os.environ,{"XDG_RUNTIME_DIR":runtime}):
            try:link=voice_chat.Link(stop,lambda *args:events.append(args))
            except PermissionError:self.skipTest("Unix sockets disabled in this sandbox")
            sock=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);sock.settimeout(2)
            try:
                sock.connect(str(link.path))
                for _ in range(100):
                    if link.client:break
                    time.sleep(.01)
                self.assertFalse(link.request("привет"))
                self.assertTrue(link.request("Пикс, привет"))
                reader=sock.makefile("rb")
                self.assertEqual(json.loads(reader.readline())["op"],"connected")
                msg=json.loads(reader.readline())
                self.assertEqual(msg["text"],"привет")
                self.assertTrue(link.busy())
                self.assertFalse(link.request("Пикс, другой запрос"))
                for op,more in [("sent",{}),("reply",{"text":"Привет!"}),("finished",{})]:
                    sock.sendall(voice_chat.encode({"op":op,"id":msg["id"],**more}))
                for _ in range(100):
                    if ("ANSWER","Привет!") in events:break
                    time.sleep(.01)
                self.assertIn(("ANSWER","Привет!"),events)
            finally:stop.set();sock.close();link.close()
            self.assertFalse(link.path.exists())

class Delivery(unittest.TestCase):
    def setUp(self):
        x=self.link=voice_chat.Link.__new__(voice_chat.Link)
        x.lock=threading.Lock();x.client=Mock();x.pending=None;x.phase="";x.auto=False;x.cooldown=0;x.deadline=0
        self.events=[];x.emit=lambda *e:self.events.append(e)
    def test_two_parts(self):
        x=self.link
        self.assertTrue(x.request("Пикс!"));x.client.sendall.assert_not_called()
        self.assertTrue(x.request("какой сегодня день?"))
        self.assertEqual(json.loads(x.client.sendall.call_args.args[0])["text"],"какой сегодня день?")
        self.assertFalse(x.speaking())
        self.assertFalse(x.request("Пикс, ещё одна"))
        x.incoming({"id":x.pending,"op":"error"})
        self.assertIn(("TEXT","какой сегодня день?"),self.events)
        x.client.sendall.assert_called_once()
    def test_no_late_send(self):
        x=self.link;x.request("Пикс")
        x.armed=time.monotonic()-1
        self.assertFalse(x.request("обычная фраза"));x.client.sendall.assert_not_called()
    def test_timeout_once(self):
        x=self.link;x.request("Пикс, привет");x.deadline=0
        x.busy();x.busy()
        self.assertEqual(self.events.count(("TEXT","привет")),1)
    def test_confirm_manual(self):
        x=self.link;x.request("Привет",manual=True)
        self.assertNotIn(("SENT","Привет"),self.events)
        x.incoming({"id":x.pending,"op":"sent"})
        self.assertIn(("SENT","Привет"),self.events)
        self.assertFalse(x.speaking())
        x.incoming({"id":x.pending,"op":"reply","text":"Да!"})
        self.assertTrue(x.speaking())

    def test_tab_switch_during_whisper(self):
        x=self.link;route=x.route()
        x.client=Mock()
        self.assertFalse(x.request("Пикс, открыть",route=route))
        x.client.sendall.assert_not_called()
        route=x.route();x.mode(True)
        self.assertFalse(x.request("до включения",route=route))
        x.client.sendall.assert_not_called()

    def test_local_stream(self):
        # Exercise peer authentication and the streaming parser on a private pair.
        x=self.link;x.stop=threading.Event()
        client,peer=socket.socketpair();peer.settimeout(2.)
        x.server=Mock();x.server.accept.return_value=(client,None)
        thread=threading.Thread(target=x.run,daemon=True);thread.start()
        try:
            with peer.makefile("rb") as reader:
                self.assertEqual(json.loads(reader.readline())["op"],"connected")
                self.assertTrue(x.request("Пикс, тест",route=x.route()))
                req=json.loads(reader.readline())
                self.assertEqual(req["text"],"тест")
                data=b"".join(voice_chat.encode(dict(op=k,id=req["id"],text="Ок")) for k in ["sent","reply","finished"])
                peer.sendall(data[:6]);peer.sendall(data[6:])
                for _ in range(100):
                    if ("ANSWER","Ок") in self.events:break
                    time.sleep(.005)
                self.assertIn(("ANSWER","Ок"),self.events)
        finally:
            x.stop.set();peer.close();thread.join(timeout=1)
            self.assertFalse(thread.is_alive())

if __name__=="__main__":unittest.main()
