"""Loopback-only local model discovery and chat protocol adapters."""
import json
from urllib.request import Request, build_opener, ProxyHandler, HTTPRedirectHandler

DEFAULT_PORTS = {"ollama": 11434, "llama.cpp": 8080}
LABELS = {"ollama": "Ollama", "llama.cpp": "llama.cpp"}

class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None

def port_number(value):
    if isinstance(value, bool) or not str(value).isascii() or not str(value).isdigit():
        raise ValueError("Укажите номер локального порта от 1 до 65535.")
    port = int(value)
    if not 1 <= port <= 65535:
        raise ValueError("Укажите номер локального порта от 1 до 65535.")
    return port

def request(port, path, data=None, timeout=4):
    port = port_number(port)
    if path not in ("/api/tags", "/api/chat", "/v1/models", "/v1/chat/completions"):
        raise ValueError("Недопустимый API локальной модели.")
    req = Request(f"http://127.0.0.1:{port}"+path,
                  data=None if data is None else json.dumps(data).encode(),
                  headers={"Content-Type": "application/json"})
    with build_opener(ProxyHandler({}), NoRedirect()).open(req, timeout=timeout) as f:
        raw = f.read(4_000_001)
        if len(raw) > 4_000_000:
            raise RuntimeError("Ответ локальной модели слишком велик.")
        result = json.loads(raw)
        if not isinstance(result, dict):
            raise ValueError("Неверный ответ локальной модели.")
        return result

def profile(p):
    backend = p.get("backend", "ollama")
    if backend not in DEFAULT_PORTS:
        raise ValueError("Неизвестный тип локальной модели.")
    port = port_number(p.get("port", DEFAULT_PORTS[backend]))
    model = p.get("model")
    if not isinstance(model, str) or not model or len(model) > 4096:
        raise ValueError("Модель не выбрана.")
    return {"mode": "local", "backend": backend, "port": port, "model": model,
            "vision": p.get("vision", backend == "ollama") is True}

def discover(llama_port=8080):
    items, errors = [], []
    for backend, port in (("ollama", 11434), ("llama.cpp", port_number(llama_port))):
        try:
            data = request(port, "/api/tags" if backend == "ollama" else "/v1/models", timeout=2)
            models = data["models" if backend == "ollama" else "data"]
            if not isinstance(models, list): raise ValueError("Неверный список моделей.")
            for m in models:
                if not isinstance(m, dict): continue
                name = m.get("name" if backend == "ollama" else "id")
                if not isinstance(name, str) or not name: continue
                architecture = m.get("architecture") or {}
                capabilities = m.get("capabilities") or []
                vision = (backend == "ollama" or
                          (isinstance(architecture, dict) and "image" in (architecture.get("input_modalities") or [])) or
                          (isinstance(capabilities, list) and "multimodal" in capabilities) or
                          (isinstance(capabilities, dict) and capabilities.get("multimodal") is True))
                items.append(profile({"backend": backend, "port": port, "model": name, "vision": vision}))
        except (OSError, ValueError, KeyError, RuntimeError) as e:
            errors.append(f"{LABELS[backend]} :{port}: {e}")
    return items, errors

def display_name(model):
    return model.replace("\\", "/").rsplit("/", 1)[-1].removesuffix(".gguf") or "Локальная модель"

def chat(p, system, question, screenshot=None, history=()):
    p = profile(p)
    user = {"role": "user", "content": question}
    if screenshot:
        if not p["vision"]:
            raise ValueError("Сервер не сообщил о поддержке изображений.")
        if p["backend"] == "ollama":
            user["images"] = [screenshot]
        else:
            user["content"] = [{"type": "text", "text": question},
                               {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,"+screenshot}}]
    payload = {"model": p["model"], "stream": False,
               "messages": [{"role": "system", "content": system}, *list(history)[-10:], user]}
    if p["backend"] == "ollama":
        payload["format"] = "json"
        text = request(p["port"], "/api/chat", payload, timeout=120)["message"]["content"]
    else:
        payload["response_format"] = {"type": "json_object"}
        payload["max_tokens"] = 1024
        text = request(p["port"], "/v1/chat/completions", payload, timeout=120)["choices"][0]["message"]["content"]
    parsed = json.loads(text)
    if not isinstance(parsed, dict):
        raise ValueError("Модель не вернула JSON-объект.")
    return parsed
