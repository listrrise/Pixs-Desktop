#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
DEST="${XDG_DATA_HOME:-$HOME/.local/share}/pixs-desktop"
BIN="$HOME/.local/bin"
[[ $EUID -ne 0 ]] || { echo "Не запускай установщик через sudo." >&2; exit 1; }
cd "$ROOT"
missing=()
kde=false
desktop="${XDG_CURRENT_DESKTOP:-}"
case "${desktop,,}" in *kde*|*plasma*) kde=true;; esac
commands=(python3 git)
if [[ ! -f .bundled-native ]]; then commands+=(cargo rustc pkg-config cc); fi
if ! $kde; then commands+=(hyprctl grim wlrctl wtype); fi
for cmd in "${commands[@]}"; do
  command -v "$cmd" >/dev/null || missing+=("$cmd")
done
if [[ ! -f .bundled-native ]]; then
for lib in egl glesv2 gtk+-3.0 gtk-layer-shell-0 cairo pangocairo gdk-pixbuf-2.0; do
  pkg-config --exists "$lib" || missing+=("$lib")
done
fi
python3 -c 'from PIL import Image' 2>/dev/null || missing+=("python-pillow")
python3 -c 'import gi,cairo; gi.require_version("Gtk","3.0"); from gi.repository import Gtk' 2>/dev/null || missing+=("python-gobject/python-cairo")
if $kde; then
  python3 -c 'import gi; gi.require_version("Gst","1.0");gi.require_version("GstVideo","1.0");from gi.repository import Gst,GstVideo; Gst.init(None); assert Gst.ElementFactory.find("pipewiresrc")' 2>/dev/null || missing+=("GStreamer PipeWire/Python bindings")
fi
if (( ${#missing[@]} )); then
  printf 'Не хватает: %s\n' "${missing[*]}" >&2
  echo 'Список пакетов KDE / Hyprland для разных дистрибутивов находится в README.md.' >&2
  exit 1
fi
if [[ ! -f .bundled-native ]]; then cargo build --release --offline --locked; fi
python3 bridge.py --self-test
mkdir -p "$DEST/assets" "$DEST/src" "$DEST/target/release" "$BIN"
if [[ "$(realpath "$DEST")" != "$ROOT" ]]; then
  install -m 755 pixs "$DEST/pixs"
  install -m 644 build.rs gpu_test.c voice_gpu.py test_voice_gpu.py bridge.py kde_portal.py wizard.py local_ai.py wallpaper.py voice.py voice_chat.py voice_browser_setup.py test_voice_chat.py test_voice.py test_local_ai.py Cargo.toml Cargo.lock README.md CHANGELOG.md "$DEST/"
  if [[ -f .bundled-native ]]; then install -m 644 .bundled-native "$DEST/"; else rm -f "$DEST/.bundled-native"; fi
  install -m 644 src/*.rs src/gpu.c src/voice_vk.cpp "$DEST/src/"
  install -m 644 assets/pixs.png "$DEST/assets/pixs.png"
  install -m 755 target/release/pixs-ui "$DEST/target/release/pixs-ui"
  install -m 755 voice_native.py "$DEST/voice_native.py"
  mkdir -p "$DEST/browser"
  install -m 644 browser/*.js browser/chromium.key "$DEST/browser/"
  if [[ -x voice-bin/whisper-cli ]]; then
    mkdir -p "$DEST/voice-bin"
    install -m 755 voice-bin/whisper-cli "$DEST/voice-bin/"
    install -m 644 voice-bin/LICENSE "$DEST/voice-bin/"
  fi
fi
# Do not replace an unrelated existing executable.
if [[ -e "$BIN/pixs" || -L "$BIN/pixs" ]]; then
  [[ -L "$BIN/pixs" && "$(readlink "$BIN/pixs")" == "$DEST/pixs" ]] || {
    echo "$BIN/pixs уже существует. Не перезаписываю. Запускай $DEST/pixs start" >&2; exit 1;
  }
else
  ln -s "$DEST/pixs" "$BIN/pixs"
fi
echo "Готово: $BIN/pixs"
echo "Если ~/.local/bin в PATH: pixs. Ctrl+C или pixs stop — отключить."
