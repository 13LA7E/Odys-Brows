#!/usr/bin/env bash
# Install Constellations for the current user on Linux (no admin rights): builds the release
# program, copies it with CEF's runtime to ~/.local/opt/constellations and adds an app-menu entry
# with its icon. Run again to update. Your browsing data (~/.local/share/Constellations) is not
# touched.
#   bash tools/installer/install_local.sh [--skip-build]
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
if [[ "${1:-}" != "--skip-build" ]]; then
    # The program finds libcef.so beside itself through the rpath set in app/shell/build.rs.
    (cd "$root" && cargo build --release -p shell --bin constellations)
fi
cef="$(linux_cef_dir "$root")"

new="$dest.new"
rm -rf "$new"
mkdir -p "$new"
cp "$root/target/release/constellations" "$new/"
stage_linux_runtime "$cef" "$new"
cp "$root/tools/installer/CEF_LICENSE.txt" "$new/"
cp -r "$root/ui" "$new/ui"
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
