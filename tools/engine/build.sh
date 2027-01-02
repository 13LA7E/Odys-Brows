#!/usr/bin/env bash
# Builds the Linux engine: CEF 158.0.7 (branch 8127) with H.264 and AAC, release, x64. See README.md.
#   bash tools/engine/build.sh [folder]        # default ~/cef-build; about 150 GB
# Safe to stop and run again: it goes on where it stopped. The log is <folder>/logs/build.log, its last
# line says REAL-EXIT: <code>. CEF_CPUS=0-11 leaves some processor threads free (default: all).
set -uo pipefail
patch="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/film-colours.patch"
base="${1:-$HOME/cef-build}"
branch=8127
commit=8900448 # the very CEF that the `cef` crate in Cargo.toml is made from
src="$base/chromium_git/chromium/src"
mkdir -p "$base"/{automate,chromium_git,work,logs}
log="$base/logs/build.log"

[[ -d "$base/depot_tools" ]] ||
    git clone -q https://chromium.googlesource.com/chromium/tools/depot_tools.git "$base/depot_tools" || exit 1
[[ -f "$base/automate/automate-git.py" ]] ||
    curl -fsSL --proto '=https' -o "$base/automate/automate-git.py" \
        https://raw.githubusercontent.com/chromiumembedded/cef/master/tools/automate/automate-git.py || exit 1
export PATH="$base/depot_tools:$PATH"

# is_official_build turns Chromium's developer assertions off. Without it the engine is slow and stops
# at the first one (our first build did).
export GN_DEFINES="is_official_build=true use_sysroot=true symbol_level=0 is_cfi=false use_thin_lto=false proprietary_codecs=true ffmpeg_branding=Chrome"
automate=(nice -n 19 taskset -c "${CEF_CPUS:-0-$(($(nproc) - 1))}" python3 "$base/automate/automate-git.py"
    "--download-dir=$base/chromium_git" "--depot-tools-dir=$base/depot_tools" "--branch=$branch" "--checkout=$commit" --x64-build)

cd "$base/work" || exit 1
if [[ ! -f "$base/sources-ready-$commit" ]]; then
    # --force-update: a download that was stopped leaves folders empty and the old engine's patches in.
    "${automate[@]}" --force-update --no-build --no-distrib >> "$base/logs/download.log" 2>&1 || {
        echo "The download failed, see $base/logs/download.log. Run this again to go on." >&2; exit 1; }
    # An official build wants Chromium's and V8's recorded profiles, which the script above does not fetch.
    (cd "$src" && python3 tools/update_pgo_profiles.py --target=linux update \
        --gs-url-base=chromium-optimization-profiles/pgo_profiles) >> "$base/logs/download.log" 2>&1 || exit 1
    (cd "$src" && python3 v8/tools/builtins-pgo/download_profiles.py download \
        --depot-tools third_party/depot_tools --check-v8-revision) >> "$base/logs/download.log" 2>&1 || exit 1
    touch "$base/sources-ready-$commit"
fi

# Our own change: HD films that the graphics chip decodes keep their colours (README.md).
git -C "$src" apply --reverse --check "$patch" 2>/dev/null || git -C "$src" apply "$patch" || exit 1

export DEPOT_TOOLS_UPDATE=0
# If memory runs out, the kernel stops this first.
echo 500 > /proc/self/oom_score_adj 2>/dev/null
echo "=== build started $(date '+%F %T') ===" >> "$log"
"${automate[@]}" --no-update --force-build --no-debug-build --build-target=cefsimple \
    --minimal-distrib-only --no-distrib-archive --no-distrib-docs >> "$log" 2>&1
rc=$?
echo "=== build ended $(date '+%F %T') ===" >> "$log"
echo "REAL-EXIT: $rc" >> "$log"
[[ $rc -eq 0 ]] && ls -d "$src"/cef/binary_distrib/*_linux64_minimal
exit $rc
