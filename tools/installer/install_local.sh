#!/usr/bin/env bash
# Install Constellations for the current user on Linux (no admin rights): builds the release
# program, copies it with CEF's runtime to ~/.local/opt/constellations and adds an app-menu entry
# with its icon. Run again to update. Your browsing data (~/.local/share/Constellations) is not
# touched.
#   bash tools/installer/install_local.sh [--skip-build | --from-github]
# --from-github builds nothing: it takes the newest release from GitHub. From 0.1.6 on, a copy
# installed here also updates itself (Settings > About).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
dest="$HOME/.local/opt/constellations"
data="${XDG_DATA_HOME:-$HOME/.local/share}"

if pgrep -f "^$dest/constellations( |$)" >/dev/null; then
    echo "Constellations is running. Close it, then run this again." >&2
    exit 1
fi

# shellcheck source=linux_runtime.sh
source "$root/tools/installer/linux_runtime.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
if [[ "${1:-}" == "--from-github" ]]; then
    api="https://api.github.com/repos/13LA7E/Odys-Brows/releases/latest"
    curl -fsSL --proto '=https' "$api" -o "$work/release.json"
    # The address and the SHA-256 GitHub keeps of the release's AppImage.
    read -r url digest < <(python3 -I -c '
import json, sys
a = [a for a in json.load(open(sys.argv[1]))["assets"] if a["name"].endswith("-x86_64.AppImage")][0]
print(a["browser_download_url"], a["digest"].removeprefix("sha256:"))' "$work/release.json")
    echo "Downloading $url"
    curl -fL --proto '=https' --retry 3 -o "$work/new.AppImage" "$url"
    echo "$digest  $work/new.AppImage" | sha256sum -c --quiet -
    chmod +x "$work/new.AppImage"
    (cd "$work" && ./new.AppImage --appimage-extract >/dev/null)
    program="$work/squashfs-root/usr/lib/constellations"
    [[ -x "$program/constellations" && -f "$program/libcef.so" ]] || { echo "The download could not be unpacked." >&2; exit 1; }
elif [[ "${1:-}" != "--skip-build" ]]; then
    # The program finds libcef.so beside itself through the rpath set in app/shell/build.rs.
    (cd "$root" && cargo build --release -p shell --bin constellations)
fi

new="$dest.new"
rm -rf "$new"
mkdir -p "$new"
if [[ -n "${program:-}" ]]; then
    cp -r "$program/." "$new/"
else
    cp "$root/target/release/constellations" "$new/"
    engine="$(linux_engine_dir "$root")"
    stage_linux_runtime "$engine" "$new"
    cp "$root/tools/installer/CEF_LICENSE.txt" "$new/"
    cp -r "$root/ui" "$new/ui"
fi
cp "$root/tools/installer/uninstall_local.sh" "$new/uninstall.sh"
rm -rf "$dest"
mv "$new" "$dest"

for icon in "$root"/tools/installer/linux-icons/*.png; do
    size="$(basename "$icon" .png)"
    install -Dm644 "$icon" "$data/icons/hicolor/${size}x${size}/apps/constellations.png"
done

mkdir -p "$data/applications"
# StartupWMClass matches the class the window reports, so the taskbar shows this entry's icon.
# %U and MimeType offer it in "Open with" and the default-browser list (owner OK, 15 Dec 2026). Nothing
# here makes it the default; the owner does that in System Settings or with xdg-settings (L-21).
# The app opens addresses it is given (L-19). The action starts it on the NVIDIA chip (L-16).
cat > "$data/applications/constellations.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Constellations
GenericName=Web Browser
Comment=Web browser with tabs drawn as a trail of stars
Exec="$dest/constellations" %U
TryExec=$dest/constellations
Icon=constellations
Terminal=false
Categories=Network;WebBrowser;
MimeType=text/html;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;
StartupWMClass=Constellations
Actions=dedicated-gpu;

[Desktop Action dedicated-gpu]
Name=Open with the dedicated graphics chip
Exec="$dest/constellations" --gpu=dedicated %U
DESKTOP

command -v update-desktop-database >/dev/null && update-desktop-database "$data/applications" || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true

echo "Installed to $dest"
echo "Find \"Constellations\" in your app menu. To remove it: bash $dest/uninstall.sh"
