#!/usr/bin/env bash
# Packs a built engine into the one archive the Linux packages use, and prints the lines to put into
# tools/installer/linux_runtime.sh.
#   bash tools/engine/pack.sh <cef_binary_..._linux64_minimal> <version, e.g. 156.0.35> [out folder]
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
[[ $# -ge 2 ]] || { sed -n '2,4p' "$0" >&2; exit 2; }
distrib="$(realpath "$1")" name="cef-linux64-$2-h264" out="${3:-$root/out/engine}"
# shellcheck source=../installer/linux_runtime.sh
source "$root/tools/installer/linux_runtime.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/flat" "$out"
cp -r "$distrib/Release/." "$distrib/Resources/." "$distrib/LICENSE.txt" "$distrib/CREDITS.html" "$work/flat/"
stage_linux_runtime "$work/flat" "$work/$name"
cp "$distrib/LICENSE.txt" "$work/$name/"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime='2026-01-01 00:00Z' -C "$work" -cf - "$name" |
    xz -6 -T4 > "$out/$name.tar.xz"
echo "ENGINE_NAME=\"$name\""
echo "ENGINE_SHA256=\"$(sha256sum "$out/$name.tar.xz" | cut -d' ' -f1)\""
