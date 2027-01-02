#!/usr/bin/env bash
# Try the location (Phase G) without touching anything of yours: opens a browser with a profile of its
# own, marked TEST. Your own browser can stay open. It asks your real desktop for the real place, and only
# after you chose "Automatic" in its settings and allowed a site. Nothing is installed.
#
#   bash tools/try-location.sh            # after: cargo build
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
[[ -x $root/target/debug/constellations ]] || { echo "Not built: run cargo build first" >&2; exit 1; }
dir=$root/target/try-location
mkdir -p "$dir"/browser/{cache,downloads}
if command -v busctl >/dev/null && busctl --system list --activatable 2>/dev/null | grep -q org.freedesktop.GeoClue2; then
    geoclue="GeoClue is there, so \"Automatic\" can work."
else
    geoclue="GeoClue is not installed, so \"Automatic\" will say that no place can be found. \"Fixed place\" works.
   To install it (CachyOS and Arch), then sign out and in again:   sudo pacman -S geoclue
   To take it away again, with what only it needed:                sudo pacman -Rns geoclue"
fi
env XDG_CONFIG_HOME="$dir/browser" XDG_DATA_HOME="$dir/browser" XDG_CACHE_HOME="$dir/browser/cache" XDG_DOWNLOAD_DIR="$dir/browser/downloads" \
    CONSTELLATIONS_TEST_LABEL=1 setsid bash "$root/tools/run-dev.sh" --window=normal >"$dir/browser.log" 2>&1 &
browser=$!
trap 'kill -TERM -- -$browser 2>/dev/null || true' EXIT
cat <<TEXT
A test browser opens, with TEST at the left in amber. Your own browser does not have that.

1. $geoclue
2. In the test browser: Settings, Privacy, Location. It is off at first. Choose "Automatic" or "Fixed place".
3. Open a site that asks where you are, such as a map, and allow it once. Don't send any form with it.
4. Settings, Privacy, Location, Websites: remove the site again. It gets nothing any more.
TEXT
read -rp "Press Enter to close the test browser. " _ || true
echo "Closed. To remove what was tried: rm -r $dir"
