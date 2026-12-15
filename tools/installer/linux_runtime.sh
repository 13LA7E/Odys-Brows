#!/usr/bin/env bash
# The CEF files a Linux install needs next to the program (L-20). One list, used by every Linux
# packaging script, so none of them forgets a file or carries one the program never loads.
#
#   source tools/installer/linux_runtime.sh
#   cef_dir="$(linux_cef_dir "$root")"            # the folder cargo unpacked CEF into (release;
#                                                 # `linux_cef_dir "$root" debug` for a debug build)
#   stage_linux_runtime "$cef_dir" "$dest"        # copies the runtime files, strips libcef.so
#
# Left out on purpose: the SDK folders (`include`, `libcef_dll`, `cmake`, `CMakeLists.txt`) and
# `archive.json` are build-time only; `chrome-sandbox` is not used, because Chromium's sandbox runs
# on user namespaces here (no setuid helper, D-031). The program finds `libcef.so` through its
# rpath ($ORIGIN, set in app/shell/build.rs), so no LD_LIBRARY_PATH is needed.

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
