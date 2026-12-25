import unittest
from unittest.mock import patch
from pathlib import Path
import tempfile
from PIL import Image
import local_ai, wallpaper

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
