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

if [[ "${1:-}" != "--skip-build" ]]; then
    # The rpath lets the program find libcef.so beside itself, without LD_LIBRARY_PATH (which
    # would also reach every program the browser starts).
    (cd "$root" && cargo rustc --release -p shell --bin constellations -- -C 'link-arg=-Wl,-rpath,$ORIGIN')
fi
cef="$(dirname "$(find "$root/target/release/build" -path '*cef_linux*' -name libcef.so -print -quit)")"

new="$dest.new"
rm -rf "$new"
mkdir -p "$new"
cp "$root/target/release/constellations" "$new/"
# Runtime files only: the SDK folders are build-time, and chrome-sandbox is not used (Chromium's
# sandbox runs on user namespaces, without a setuid helper).
for f in "$cef"/*.so "$cef"/*.so.1 "$cef"/*.pak "$cef"/*.bin "$cef"/icudtl.dat \
         "$cef"/vk_swiftshader_icd.json "$cef"/CREDITS.html "$cef"/locales; do
    cp -r "$f" "$new/"
done
strip --strip-unneeded "$new/libcef.so"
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
# No %U and no MimeType yet: the app does not open addresses given to it (L-19).
cat > "$data/applications/constellations.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Constellations
GenericName=Web Browser
Comment=Web browser with tabs drawn as a trail of stars
Exec="$dest/constellations"
TryExec=$dest/constellations
Icon=constellations
Terminal=false
Categories=Network;WebBrowser;
StartupWMClass=Constellations
DESKTOP

command -v update-desktop-database >/dev/null && update-desktop-database "$data/applications" || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true

echo "Installed to $dest"
echo "Find \"Constellations\" in your app menu. To remove it: bash $dest/uninstall.sh"
