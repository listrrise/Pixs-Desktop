#!/usr/bin/env bash
# Install/update into a persistent user directory, then launch the right experience.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
./install.sh
dest="${XDG_DATA_HOME:-$HOME/.local/share}/pixs-desktop"
if [[ "${1:-}" == "--voice-browser" ]]; then
  shift
  python3 "$dest/voice_browser_setup.py"
elif [[ -d "$dest/browser-extension" ]]; then
  python3 "$dest/voice_browser_setup.py"
fi
exec "${XDG_DATA_HOME:-$HOME/.local/share}/pixs-desktop/pixs" "$@"
