#!/usr/bin/env bash
# Remove Constellations for the current user (installed by install_local.sh). Your browsing data
# in ~/.local/share/Constellations is kept.
set -euo pipefail
dest="$HOME/.local/opt/constellations"
data="${XDG_DATA_HOME:-$HOME/.local/share}"

if pgrep -f "^$dest/constellations( |$)" >/dev/null; then
    echo "Constellations is running. Close it, then run this again." >&2
    exit 1
fi
rm -f "$data/applications/constellations.desktop"
rm -f "$data"/icons/hicolor/*/apps/constellations.png
rm -rf "$dest"
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true
echo "Constellations removed."
