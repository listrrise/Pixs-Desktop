"""Private, bounded pipe to a persistent Vulkan Whisper context."""
import os
import re
import select
import struct
import subprocess
import time


def binary(root):
    return root / "voice" / "vulkan-1.8.4-r2" / "pixs-voice-vk"


class Worker:
    def __init__(self, path, model, check):
        self.check = check
        lang = os.getenv("PIXS_WHISPER_LANG", "ru")
        if not re.fullmatch(r"[a-z]{2,3}|auto", lang):
            lang = "ru"
        self.proc = subprocess.Popen(
            [str(path), str(model), lang], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, bufsize=0,
        )
        try:
            self.input = self.proc.stdin.fileno()
            self.output = self.proc.stdout.fileno()
            os.set_blocking(self.input, False)
            os.set_blocking(self.output, False)
            self.device = self.read_frame(time.monotonic() + 120)
            if not self.device.startswith("Vulkan"):
                raise RuntimeError("Whisper не подтвердил запуск Vulkan.")
            self.infer(bytes(64000), timeout=120)  # warm up without mic or chat
        except BaseException:
            self.close()
            raise

    def close(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
        self.proc.stdin.close()
        self.proc.stdout.close()

    def wait(self, deadline, writing=False):
        while True:
            self.check()
            if time.monotonic() >= deadline:
                raise RuntimeError("Время ожидания Vulkan истекло.")
            r, w, _ = select.select([] if writing else [self.output],
                                    [self.input] if writing else [], [], .08)
            if r or w:
                return

    def read(self, size, deadline):
        data = bytearray()
        while len(data) < size:
            self.wait(deadline)
            chunk = os.read(self.output, size - len(data))
            if not chunk:
                code = self.proc.poll()
                if code is None:
                    try:
                        code = self.proc.wait(timeout=.2)
                    except subprocess.TimeoutExpired:
                        pass
                reason = {10: "Нет аппаратного Vulkan. Проверь драйвер.",
                          11: "Whisper не смог запустить Vulkan с этой моделью.",
                          15: "Сбой распознавания Vulkan.",
                          -4: "Vulkan Whisper получил SIGILL."}
                raise RuntimeError(reason.get(code, f"Процесс Vulkan завершился ({code})."))
            data.extend(chunk)
        return data

    def read_frame(self, deadline):
        size, = struct.unpack("<I", self.read(4, deadline))
        if size > 16384:
            raise RuntimeError("Слишком большой ответ Vulkan.")
        return self.read(size, deadline).decode("utf-8", errors="replace")

    def infer(self, pcm, timeout=20):
        if len(pcm) % 2 or not (2 <= len(pcm) <= 480000):
            raise ValueError("Неверный размер звукового фрагмента")
        deadline = time.monotonic() + timeout
        data = memoryview(struct.pack("<I", len(pcm)) + pcm)
        while data:
            self.wait(deadline, writing=True)
            sent = os.write(self.input, data)
            if not sent:
                raise RuntimeError("Vulkan не принял фрагмент.")
            data = data[sent:]
        return self.read_frame(deadline)
