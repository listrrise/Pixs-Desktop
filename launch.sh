#!/usr/bin/env bash
# Install/update into a persistent user directory, then launch the right experience.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
./install.sh
exec "${XDG_DATA_HOME:-$HOME/.local/share}/pixs-desktop/pixs" "$@"
