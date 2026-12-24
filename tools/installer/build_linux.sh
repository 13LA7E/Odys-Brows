#!/usr/bin/env bash
# Builds the Linux packages (P9-01, L-22): an AppImage and a .deb, in out/installer/.
#   bash tools/installer/build_linux.sh [--skip-build] [--no-appimage] [--no-deb]
# The .deb needs `dpkg-deb` and `dpkg-shlibdeps` (package dpkg-dev); the AppImage needs `appimagetool`
# (downloaded once, version and SHA-256 pinned below, into out/tools/). CI runs this and then
# installs and starts both (`.github/workflows/release.yml`).
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
out="$root/out/installer"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"

# Pinned: https://github.com/AppImage/appimagetool/releases/tag/1.9.1 (the asset's digest on GitHub
# is the same SHA-256).
APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"

build=1 appimage=1 deb=1
for a in "$@"; do
    case "$a" in
        --skip-build) build=0 ;;
        --no-appimage) appimage=0 ;;
        --no-deb) deb=0 ;;
        *) echo "Unknown option: $a" >&2; exit 2 ;;
    esac
done

# shellcheck source=linux_runtime.sh
source "$root/tools/installer/linux_runtime.sh"
if [[ $build -eq 1 ]]; then
    (cd "$root" && cargo build --release -p shell --bin constellations)
fi
cef="$(linux_engine_dir "$root")"
mkdir -p "$out"

# One tree with everything the program needs next to it (the rpath is $ORIGIN, build.rs).
program="$out/program"
rm -rf "$program"
mkdir -p "$program"
cp "$root/target/release/constellations" "$program/"
stage_linux_runtime "$cef" "$program"
cp "$root/tools/installer/CEF_LICENSE.txt" "$program/"
cp -r "$root/ui" "$program/ui"

# The menu entry. MimeType and %U make it a choice in "Open with" and the default-browser list;
# nothing here makes it the default.
desktop() {  # $1 = the command
    cat <<EOF2
[Desktop Entry]
Type=Application
Name=Constellations
GenericName=Web Browser
Comment=Web browser with tabs drawn as a trail of stars
Exec=$1 %U
Icon=constellations
Terminal=false
Categories=Network;WebBrowser;
MimeType=text/html;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;
StartupWMClass=Constellations
Actions=dedicated-gpu;

[Desktop Action dedicated-gpu]
Name=Open with the dedicated graphics chip
Exec=$1 --gpu=dedicated %U
EOF2
}

if [[ $appimage -eq 1 ]]; then
    echo "=== AppImage ==="
    tool="$root/out/tools/appimagetool-x86_64.AppImage"
    if [[ ! -x "$tool" ]] || ! echo "$APPIMAGETOOL_SHA256  $tool" | sha256sum -c --quiet - 2>/dev/null; then
        mkdir -p "$root/out/tools"
        curl -fL --retry 3 -o "$tool" "$APPIMAGETOOL_URL"
        echo "$APPIMAGETOOL_SHA256  $tool" | sha256sum -c - || { rm -f "$tool"; echo "appimagetool does not match its pinned SHA-256." >&2; exit 1; }
        chmod +x "$tool"
    fi
    appdir="$out/Constellations.AppDir"
    rm -rf "$appdir"
    mkdir -p "$appdir/usr/lib" "$appdir/usr/share/applications"
    cp -r "$program" "$appdir/usr/lib/constellations"
    for icon in "$root"/tools/installer/linux-icons/*.png; do
        size="$(basename "$icon" .png)"
        install -Dm644 "$icon" "$appdir/usr/share/icons/hicolor/${size}x${size}/apps/constellations.png"
    done
    cp "$root/tools/installer/linux-icons/256.png" "$appdir/constellations.png"
    cp "$root/tools/installer/linux-icons/256.png" "$appdir/.DirIcon"
    desktop constellations > "$appdir/constellations.desktop"
    cp "$appdir/constellations.desktop" "$appdir/usr/share/applications/"
    cat > "$appdir/AppRun" <<'EOF2'
#!/bin/sh
# The program finds libcef.so beside itself (rpath $ORIGIN); nothing else to set.
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/lib/constellations/constellations" "$@"
EOF2
    chmod +x "$appdir/AppRun"
    rm -f "$out/Constellations-$version-x86_64.AppImage"
    # Run the tool without FUSE (CI runners and containers have none); the runtime is fetched by it.
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$appdir" "$out/Constellations-$version-x86_64.AppImage"
    ls -l "$out/Constellations-$version-x86_64.AppImage"
fi

if [[ $deb -eq 1 ]]; then
    echo "=== .deb ==="
    command -v dpkg-deb >/dev/null || { echo "dpkg-deb not found (apt install dpkg-dev)." >&2; exit 1; }
    command -v dpkg-shlibdeps >/dev/null || { echo "dpkg-shlibdeps not found (apt install dpkg-dev)." >&2; exit 1; }
    pkg="$out/deb/constellations_${version}_amd64"
    rm -rf "$pkg"
    mkdir -p "$pkg/DEBIAN" "$pkg/opt" "$pkg/usr/bin" "$pkg/usr/share/applications" "$pkg/usr/share/doc/constellations"
    cp -r "$program" "$pkg/opt/constellations"
    ln -s /opt/constellations/constellations "$pkg/usr/bin/constellations"
    for icon in "$root"/tools/installer/linux-icons/*.png; do
        size="$(basename "$icon" .png)"
        install -Dm644 "$icon" "$pkg/usr/share/icons/hicolor/${size}x${size}/apps/constellations.png"
    done
    desktop constellations > "$pkg/usr/share/applications/constellations.desktop"
    cp "$root/tools/installer/CEF_LICENSE.txt" "$pkg/usr/share/doc/constellations/"
    printf 'Constellations %s\nChromium Embedded Framework: see CEF_LICENSE.txt\n' "$version" > "$pkg/usr/share/doc/constellations/copyright"

    # The libraries it needs from the system (dpkg-shlibdeps wants a debian/control to read). GTK 3 is
# not linked by the program but loaded by Chromium for the file dialogs, so it is named by hand.
    scratch="$(mktemp -d)"
    mkdir -p "$scratch/debian"
    printf 'Source: constellations\n\nPackage: constellations\nArchitecture: amd64\n' > "$scratch/debian/control"
    depends="$(cd "$scratch" && dpkg-shlibdeps -O -l"$pkg/opt/constellations" \
        -e"$pkg/opt/constellations/constellations" -e"$pkg/opt/constellations/libcef.so" 2>"$scratch/shlibdeps.log" \
        | sed -n 's/^shlibs:Depends=//p')"
    cat "$scratch/shlibdeps.log" >&2
    rm -rf "$scratch"
    [[ -n "$depends" ]] || { echo "dpkg-shlibdeps found no dependencies." >&2; exit 1; }
    size_kb="$(du -sk "$pkg" | cut -f1)"
    cat > "$pkg/DEBIAN/control" <<EOF2
Package: constellations
Version: ${version}
Section: web
Priority: optional
Architecture: amd64
Installed-Size: ${size_kb}
Depends: ${depends}, libgtk-3-0t64 | libgtk-3-0
Recommends: libsecret-1-0, gnome-keyring | kwalletmanager
Maintainer: Constellations Authors <noreply@constellations.browser>
Homepage: https://github.com/13LA7E/Odys-Brows
Description: A desktop web browser with tabs drawn as a trail of stars
 A floating command bar at the bottom, a sky behind everything, and optional
 AI that works with a local model, an API key or your own server. Runs under
 X11 and, through XWayland, on Wayland.
EOF2
    rm -f "$out/constellations_${version}_amd64.deb"
    dpkg-deb --root-owner-group -Zxz --build "$pkg" "$out/constellations_${version}_amd64.deb"
    ls -l "$out/constellations_${version}_amd64.deb"
fi
echo "Done: $out"
