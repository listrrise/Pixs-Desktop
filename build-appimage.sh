#!/usr/bin/env bash
# Thin native AppImage: GTK / Python / portal dependencies are provided by the host.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
command -v appimagetool >/dev/null || { echo "Install official appimagetool first (see README)."; exit 1; }
cargo build --release --locked --offline
[[ -x voice-bin/whisper-cli ]] || ./build-whisper.sh
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
app="$stage/Pixs.AppDir"
mkdir -p "$app/usr/share/pixs/target/release" "$app/usr/share/pixs/assets" "$app/usr/share/pixs/src"
root="$app/usr/share/pixs"
cp voice_gpu.py test_voice_gpu.py build.rs gpu_test.c pixs install.sh launch.sh bridge.py kde_portal.py wizard.py local_ai.py wallpaper.py voice.py voice_chat.py voice_native.py voice_browser_setup.py test_voice_chat.py test_voice.py test_local_ai.py Cargo.toml Cargo.lock README.md CHANGELOG.md "$root/"
cp src/*.rs src/gpu.c src/voice_vk.cpp "$root/src/"
cp assets/pixs.png "$root/assets/"
cp -r voice-bin browser "$root/"
cp target/release/pixs-ui "$root/target/release/"
touch "$root/.bundled-native"
cat > "$app/AppRun" <<'APP'
#!/bin/sh
set -eu
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/share/pixs/launch.sh" "$@"
APP
chmod +x "$app/AppRun"
cat > "$app/pixs.desktop" <<'DESKTOP'
[Desktop Entry]
Name=Pixs Desktop
Exec=AppRun
Icon=pixs
Type=Application
Categories=Utility;
Terminal=true
DESKTOP
cp assets/pixs.png "$app/pixs.png"
ARCH="$(uname -m)" appimagetool "$app" "Pixs-Desktop-1.10.0-$(uname -m).AppImage"
