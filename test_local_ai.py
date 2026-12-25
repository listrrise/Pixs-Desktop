import unittest
from unittest.mock import patch
from pathlib import Path
import tempfile
from PIL import Image
import local_ai, wallpaper

class TestKdePortal(unittest.TestCase):
    def setUp(self):
        try:
            import kde_portal
        except ModuleNotFoundError as e:
            self.skipTest("PyGObject unavailable: "+str(e))
        self.k=kde_portal
    def test_api_identifiers(self):
        from unittest.mock import Mock
        k=self.k
        self.assertEqual(k.BUS,"org.freedesktop.portal.Desktop")
        self.assertEqual(k.REMOTE,"org.freedesktop.portal.RemoteDesktop")
        self.assertEqual(k.CAST,"org.freedesktop.portal.ScreenCast")
        self.assertEqual(k.REQUEST,"org.freedesktop.portal.Request")
        self.assertEqual(k.SESSION,"org.freedesktop.portal.Session")
        bus=Mock()
        xml='<node><interface name="'+k.REMOTE+'"/><interface name="'+k.CAST+'"/></node>'
        bus.call_sync.return_value=k.V("(s)",(xml,))
        k.require_interfaces(bus)
        args=bus.call_sync.call_args.args
        self.assertEqual(args[:4],(k.BUS,k.PATH,"org.freedesktop.DBus.Introspectable","Introspect"))
        bus.call_sync.return_value=k.V("(s)",("<node/>",))
        with self.assertRaises(RuntimeError):k.require_interfaces(bus)
    def test_shortcut_keycodes_and_release(self):
        from unittest.mock import Mock,patch
        k=self.k
        import bridge
        for key in bridge.KEYS|set("abcdefghijklmnopqrstuvwxyz0123456789"):
            self.assertTrue(k.shortcut_events(key))
        self.assertEqual(k.shortcut_events("Ctrl+T"),[29,20])
        self.assertEqual(k.shortcut_events("Ctrl+Shift+Tab"),[29,42,15])
        portal=k.Portal.__new__(k.Portal);portal.held_keys=[];portal.alive=Mock(return_value=True)
        portal.call=Mock()
        with patch("kde_portal.time.sleep"):
            portal.key("Ctrl+T")
        self.assertEqual([x.args for x in portal.call.call_args_list],[
            ("NotifyKeyboardKeycode","iu",29,1),("NotifyKeyboardKeycode","iu",20,1),
            ("NotifyKeyboardKeycode","iu",20,0),("NotifyKeyboardKeycode","iu",29,0)])
        self.assertFalse(portal.held_keys)
    def test_release_survives_failed_events(self):
        from unittest.mock import Mock,patch
        k=self.k;portal=k.Portal.__new__(k.Portal);portal.held_keys=[];portal.alive=Mock(return_value=True)
        # Main key release timeout must not prevent release of Ctrl.
        portal.call=Mock(side_effect=[None,None,RuntimeError("timeout"),None,None])
        with patch("kde_portal.time.sleep"):portal.key("Ctrl+T")
        self.assertEqual(portal.call.call_args_list[3].args,("NotifyKeyboardKeycode","iu",29,0))
        self.assertFalse(portal.held_keys)
        # A press that may have reached KWin but timed out still gets a release.
        portal.call=Mock(side_effect=[None,RuntimeError("press timeout"),None,None])
        with patch("kde_portal.time.sleep"),self.assertRaises(RuntimeError):portal.key("Ctrl+T")
        self.assertEqual(portal.call.call_args_list[-1].args,("NotifyKeyboardKeycode","iu",29,0))
        self.assertFalse(portal.held_keys)
        # If both release attempts fail, revoke the session.
        portal.call=Mock(side_effect=[None,None,RuntimeError("1"),None,RuntimeError("2")])
        portal.close=Mock()
        with patch("kde_portal.time.sleep"),self.assertRaises(RuntimeError):portal.key("Ctrl+T")
        portal.close.assert_called_once()
    def test_request_and_close(self):
        from unittest.mock import Mock
        k=self.k
        portal=k.Portal.__new__(k.Portal);portal.bus=Mock();portal.bus.get_unique_name.return_value=":1.9"
        def subscribe(bus,iface,signal,path,*args):
            self.assertEqual((bus,iface,signal),(k.BUS,k.REQUEST,"Response"))
            self.assertIn("/request/1_9/pixs_",path);portal.callback=args[-1];return 1
        portal.bus.signal_subscribe.side_effect=subscribe
        def call(bus,path,iface,method,params,*args):
            self.assertEqual((bus,path,iface,method),(k.BUS,k.PATH,k.REMOTE,"CreateSession"))
            token=params.unpack()[0]["handle_token"]
            request=k.PATH+"/request/1_9/"+token
            portal.callback(None,None,request,k.REQUEST,"Response",k.V("(ua{sv})",(0,{"session_handle":k.V("s",k.PATH+"/session/1_9/test")})))
            return k.V("(o)",(request,))
        portal.bus.call_sync.side_effect=call
        result=portal.request(k.REMOTE,"CreateSession","(a{sv})",[],{})
        self.assertIn("session_handle",result)
        portal.session=result["session_handle"];portal.sub=1;portal.closed=False
        portal.bus.call_sync.side_effect=None
        portal.close()
        self.assertEqual(portal.bus.call_sync.call_args.args[:4],(k.BUS,result["session_handle"],k.SESSION,"Close"))
        self.assertTrue(portal.closed)

class TestLocalAI(unittest.TestCase):
    def test_discovery(self):
        def fake(port,path,**kw):
            if port==11434:return {"models":[{"name":"old"}]}
            self.assertEqual(port,9090)
            return {"data":[{"id":"gguf","architecture":{"input_modalities":["text","image"]}},
                            {"id":"text","architecture":{"input_modalities":["text"]}}]}
        with patch("local_ai.request",side_effect=fake):
            items,errors=local_ai.discover(9090)
        self.assertFalse(errors);self.assertEqual([x["backend"] for x in items],["ollama","llama.cpp","llama.cpp"])
        self.assertTrue(items[1]["vision"]);self.assertFalse(items[2]["vision"])
    def test_chat_protocol(self):
        def fake(port,path,data,timeout):
            if path=="/api/chat":
                self.assertEqual(port,11434);self.assertEqual(data["format"],"json")
                self.assertEqual(data["messages"][1]["images"],["abc"])
                return {"message":{"content":'{"reply":"hi","action":null}'}}
            self.assertEqual(path,"/v1/chat/completions");self.assertEqual(port,8080)
            self.assertEqual(data["response_format"],{"type":"json_object"})
            self.assertEqual(data["messages"][1]["content"][1]["image_url"]["url"],"data:image/jpeg;base64,abc")
            return {"choices":[{"message":{"content":'{"reply":"hi","action":null}'}}]}
        with patch("local_ai.request",side_effect=fake):
            self.assertEqual(local_ai.chat({"model":"legacy"},"system","question","abc")["reply"],"hi")
            self.assertEqual(local_ai.chat({"backend":"llama.cpp","model":"gguf","vision":True},"system","question","abc")["reply"],"hi")
            with self.assertRaises(ValueError):local_ai.chat({"backend":"llama.cpp","model":"text"},"s","q","abc")
    def test_display_and_history(self):
        self.assertEqual(local_ai.display_name("/home/user/ai/Qwen3.5-9B-Q4_K_M.gguf"),"Qwen3.5-9B-Q4_K_M")
        history=[{"role":"user","content":"first"},{"role":"assistant","content":"previous"}]
        with patch("local_ai.request",return_value={"choices":[{"message":{"content":'{"reply":"hi","action":null}'}}]}) as request:
            local_ai.chat({"backend":"llama.cpp","model":"/models/q.gguf"},"system","question",history=history)
        payload=request.call_args.args[2]
        self.assertEqual(payload["model"],"/models/q.gguf")
        self.assertEqual(payload["messages"][1:3],history)
        self.assertEqual(payload["messages"][-1]["content"],"question")
    def test_constrained_schema_and_retry(self):
        import bridge
        p={"backend":"llama.cpp","model":"test"}
        bad={"reply":"Открываю","action":{"op":"open","app":"browser"}}
        good={"reply":"Могу нажать","action":{"op":"key","key":"Ctrl+L"}}
        with patch("local_ai.chat",side_effect=[bad,good]) as chat:
            self.assertEqual(local_ai.ask_model(p,"test",None,[],bridge.validate,bridge.ACTION_LABELS),("Могу нажать",good["action"]))
            self.assertEqual(chat.call_count,2)
            self.assertEqual(chat.call_args.kwargs["schema"],local_ai.RESPONSE_SCHEMA)
        with patch("local_ai.chat",return_value=bad):
            text,action=local_ai.ask_model(p,"test",None,[],bridge.validate,bridge.ACTION_LABELS)
            self.assertIsNone(action);self.assertIn("не выполнено",text)
        for action in (None, {}, "none", {"op":"none"}):
            self.assertEqual(local_ai.extract_proposal({"reply":"Привет","action":action},bridge.validate,bridge.ACTION_LABELS),("Привет",None))
        for action in ({"op":"stop"},{"op":"click","x":-1,"y":0},{"op":"exec","text":"test"}):
            with self.assertRaises(ValueError):local_ai.extract_proposal({"reply":"x","action":action},bridge.validate,bridge.ACTION_LABELS)
        with patch("local_ai.request",return_value={"choices":[{"message":{"content":'{"reply":"hi","action":null}'}}]}) as request:
            local_ai.chat(p,"s","q",schema=local_ai.RESPONSE_SCHEMA)
            self.assertEqual(request.call_args.args[2]["response_format"]["schema"],local_ai.RESPONSE_SCHEMA)
    def test_loopback_restrictions(self):
        for value in ("http://example.com",0,65536,True,"1/abc"):
            with self.assertRaises(ValueError):local_ai.port_number(value)
        with self.assertRaises(ValueError):local_ai.request(8080,"https://outside.invalid")
        self.assertIsNone(local_ai.NoRedirect().redirect_request(None,None,None,None,None))
    def test_wallpaper(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"wall.png";Image.new("RGB",(32,32),(30,70,230)).save(p)
            r,g,b=wallpaper.accent(p);self.assertGreater(b,r);self.assertGreater(b,g)
            self.assertIsNone(wallpaper.local_path("https://example.com/image.jpg"))

if __name__=="__main__":unittest.main()
