#!/usr/bin/env bash
# The CEF files a Linux install needs next to the program (L-20). One list, used by every Linux
# packaging script, so none of them forgets a file or carries one the program never loads.
#
#   source tools/installer/linux_runtime.sh
#   engine_dir="$(linux_engine_dir "$root")"      # our own engine, with H.264 and AAC (D-049): what the
#                                                 # packages carry; downloaded once, SHA-256 checked
#   cef_dir="$(linux_cef_dir "$root")"            # the folder cargo unpacked CEF into (release;
#                                                 # `linux_cef_dir "$root" debug` for a debug build)
#   stage_linux_runtime "$cef_dir" "$dest"        # copies the runtime files, strips libcef.so
#
# Left out on purpose: the SDK folders (`include`, `libcef_dll`, `cmake`, `CMakeLists.txt`) and
# `archive.json` are build-time only; `chrome-sandbox` is not used, because Chromium's sandbox runs
# on user namespaces here (no setuid helper, D-031). The program finds `libcef.so` through its
# rpath ($ORIGIN, set in app/shell/build.rs), so no LD_LIBRARY_PATH is needed.

# The engine in the packages: built with tools/engine/ and kept as a release of its own. A new engine
# gets a new name; a published one is never replaced.
ENGINE_NAME="cef-linux64-156.0.35-h264"
ENGINE_SHA256="90ef902cedc6c65de3344729158f2dff2ffaf55b606c63da1b92f528cecc5f57"
ENGINE_URL="https://github.com/13LA7E/Odys-Brows/releases/download/engine-linux-156.0.35/$ENGINE_NAME.tar.xz"

linux_engine_dir() {
    local store="$1/out/engine" archive
    archive="$store/$ENGINE_NAME.tar.xz"
    mkdir -p "$store"
    if [[ ! -f "$archive" ]] || ! echo "$ENGINE_SHA256  $archive" | sha256sum -c --status - >&2; then
        echo "Downloading the engine: $ENGINE_URL" >&2
        curl -fL --proto '=https' --retry 3 -o "$archive.part" "$ENGINE_URL" >&2 || return 1
        echo "$ENGINE_SHA256  $archive.part" | sha256sum -c --status - >&2 || {
            rm -f "$archive.part"; echo "The engine does not match its pinned SHA-256." >&2; return 1; }
        mv "$archive.part" "$archive"
    fi
    # Unpacked again each time, so what is packaged is always what was checked.
    rm -rf "${store:?}/$ENGINE_NAME"
    tar -C "$store" -xf "$archive" || return 1
    echo "$store/$ENGINE_NAME"
}

linux_cef_dir() {
    local found
    local profile="${2:-release}"
    found="$(find "$1/target/$profile/build" -path '*cef_linux*' -name libcef.so -print -quit)"
    [[ -n "$found" ]] || { echo "CEF runtime not found: run cargo build ($profile) first." >&2; return 1; }
    dirname "$found"
}

stage_linux_runtime() {
    local cef="$1" dest="$2" f
    mkdir -p "$dest"
    for f in "$cef"/*.so "$cef"/*.so.1 "$cef"/*.pak "$cef"/*.bin "$cef"/icudtl.dat \
             "$cef"/vk_swiftshader_icd.json "$cef"/CREDITS.html "$cef"/locales; do
        cp -r "$f" "$dest/"
    done
    # Debug symbols are about half of the file.
    strip --strip-unneeded "$dest/libcef.so"
}
