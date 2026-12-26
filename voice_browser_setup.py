#!/usr/bin/env python3
"""Install native messaging allowlists and create unpacked extensions for user review."""
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import tempfile

ROOT=Path(__file__).resolve().parent
HOST="org.pixs.voice"
FIREFOX_ID="pixs-voice@pixs.desktop"

def atomic_json(path,obj):
    path.parent.mkdir(parents=True,exist_ok=True)
    fd,tmp=tempfile.mkstemp(prefix=".pixs-",dir=path.parent)
    try:
        with os.fdopen(fd,"w") as f:json.dump(obj,f,ensure_ascii=False,indent=2)
        os.replace(tmp,path)
    finally:Path(tmp).unlink(missing_ok=True)

def main():
    data=Path(os.environ.get("XDG_DATA_HOME") or Path.home()/".local/share")/"pixs-desktop"
    config=Path(os.environ.get("XDG_CONFIG_HOME") or Path.home()/".config")
    key=(ROOT/"browser/chromium.key").read_text().strip()
    chrome_id="".join(chr(ord("a")+int(ch,16)) for ch in hashlib.sha256(base64.b64decode(key)).hexdigest()[:32])
    native=data/"voice_native.py"
    if not native.exists():raise RuntimeError("Запусти ./install.sh перед подключением браузера")
    native.chmod(0o755)
    common={"name":"Pixs Voice","version":"1.10.1","description":"Локальный голосовой диалог Pixs с выбранной вкладкой ChatGPT","permissions":["nativeMessaging"],"content_scripts":[{"matches":["https://chatgpt.com/*"],"js":["content.js"],"run_at":"document_idle"}]}
    for browser in ("firefox","chromium"):
        dest=data/"browser-extension"/browser;dest.mkdir(parents=True,exist_ok=True)
        for file in ("content.js","background.js"):shutil.copyfile(ROOT/"browser"/file,dest/file)
        if browser=="firefox":
            manifest={**common,"manifest_version":2,"permissions":["nativeMessaging","storage","activeTab","https://chatgpt.com/*"],"browser_action":{"default_title":"Подключить/отключить Pixs"},"background":{"scripts":["background.js"]},"browser_specific_settings":{"gecko":{"id":FIREFOX_ID}}}
            paths=[Path.home()/".mozilla/native-messaging-hosts"]
            allow={"allowed_extensions":[FIREFOX_ID]}
        else:
            manifest={**common,"manifest_version":3,"permissions":["nativeMessaging","storage","activeTab"],"host_permissions":["https://chatgpt.com/*"],"action":{"default_title":"Подключить/отключить Pixs"},"background":{"service_worker":"background.js"},"key":key}
            paths=[config/"chromium/NativeMessagingHosts",config/"google-chrome/NativeMessagingHosts",config/"BraveSoftware/Brave-Browser/NativeMessagingHosts"]
            allow={"allowed_origins":["chrome-extension://"+chrome_id+"/"]}
        atomic_json(dest/"manifest.json",manifest)
        for path in paths:
            atomic_json(path/(HOST+".json"),{"name":HOST,"description":"Pixs local voice link","path":str(native),"type":"stdio",**allow})
        print(f"{browser}: {dest}")
    print("Firefox: about:debugging#/runtime/this-firefox → Load Temporary Add-on → firefox/manifest.json (после перезапуска Firefox подключить заново).")
    print("Chromium/Chrome: chrome://extensions → режим разработчика → загрузить распакованное → chromium.")
    print("Перезагрузи расширение и вкладку chatgpt.com, открой нужный диалог, нажми Pixs Voice один раз и включи микрофон. Повторный клик отключит автоподключение.")
if __name__=="__main__":main()
