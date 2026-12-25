#!/usr/bin/env python3
"""Native messaging proxy. Browser allowlist is configured by explicit setup."""
import json
import os
from pathlib import Path
import socket
import struct
import sys
import threading
from voice_chat import socket_path,encode,LIMIT

def send(obj):
    data=json.dumps(obj,ensure_ascii=False).encode()
    sys.stdout.buffer.write(struct.pack("<I",len(data))+data);sys.stdout.buffer.flush()

def read_exact(n):
    result=bytearray()
    while len(result)<n:
        part=os.read(0,n-len(result))
        if not part:break
        result.extend(part)
    return bytes(result)

def main():
    sock=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
    try:sock.connect(str(socket_path()))
    except (OSError,RuntimeError) as e:
        send({"op":"error","message":"Включи микрофон в Pixs, затем подключи вкладку снова."});return
    def stdin():
        try:
            while True:
                head=read_exact(4)
                if len(head)!=4:break
                length=struct.unpack("<I",head)[0]
                if not 0<length<=LIMIT:break
                raw=read_exact(length)
                if len(raw)!=length:break
                obj=json.loads(raw)
                if isinstance(obj,dict):sock.sendall(encode(obj))
        except (OSError,ValueError):pass
        finally:
            try:sock.shutdown(socket.SHUT_RDWR)
            except OSError:pass
    threading.Thread(target=stdin,daemon=True).start()
    try:
        for line in sock.makefile("rb"):
            if len(line)>LIMIT:break
            send(json.loads(line))
    except (OSError,ValueError):pass
    finally:sock.close()

if __name__=="__main__":main()
