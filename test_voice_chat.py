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
                self.assertTrue(link.request("Пикс, другой запрос"))
                for op,more in [("sent",{}),("reply",{"text":"Привет!"}),("finished",{})]:
                    sock.sendall(voice_chat.encode({"op":op,"id":msg["id"],**more}))
                for _ in range(100):
                    if ("ANSWER","Привет!") in events:break
                    time.sleep(.01)
                self.assertIn(("ANSWER","Привет!"),events)
            finally:stop.set();sock.close();link.close()
            self.assertFalse(link.path.exists())
if __name__=="__main__":unittest.main()
