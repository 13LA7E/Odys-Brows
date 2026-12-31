#!/usr/bin/env bash
# Try "Match my system" (S-06) without touching anything of yours: opens a browser with a profile of
# its own and a shell for changing the shared look. Both, and the service, are in target/try-look and
# end with "exit". Your own browser can stay open. Passwords are off in it: it does not get to the
# system's password store.
#
#   bash tools/try-system-look.sh
#
# Needs this program (cargo build) and star-settings (STAR_SETTINGS_BUILD, else ~/Projects/firmament).
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
settings=${STAR_SETTINGS_BUILD:-$HOME/Projects/firmament/target/release}
for program in "$settings/star-settingsd" "$settings/star-settings" "$root/target/debug/constellations"; do
    [[ -x $program ]] || { echo "Not built: $program" >&2; exit 1; }
done
dir=$root/target/try-look
mkdir -p "$dir"/{browser/cache,browser/downloads,config}
mkdir -p -m 700 "$dir/run"; mkdir -p "$dir/run/star-settings"
socket=$dir/run/star-settings/socket
rm -f "$socket"

# Only what is named here is passed on, so without the first the service would use ~/.config.
systemd-socket-activate -E XDG_CONFIG_HOME="$dir/config" -E XDG_RUNTIME_DIR="$dir/run" \
    -E DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}" \
    -l "$socket" "$settings/star-settingsd" --idle 86400 2>"$dir/service.log" &
service=$!
# By folder and not with --profile-dir, so that a private window opened from it is in there too.
env XDG_CONFIG_HOME="$dir/browser" XDG_DATA_HOME="$dir/browser" XDG_CACHE_HOME="$dir/browser/cache" \
    XDG_DOWNLOAD_DIR="$dir/browser/downloads" DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent \
    CONSTELLATIONS_TEST_LABEL=1 CONSTELLATIONS_STAR_SETTINGS="$socket" setsid bash "$root/tools/run-dev.sh" --window=normal >"$dir/browser.log" 2>&1 &
browser=$!
# The browser and its private windows are a group of their own.
trap 'kill -TERM -- -$browser 2>/dev/null || true; kill $service 2>/dev/null || true; rm -f "$socket"' EXIT

cat <<'TEXT'
A test browser opens. It says "Test browser" at the top and TEST at the left, in amber. Your own
browser does not.

1. In the test browser, open Settings (the lowest button at the left), then Appearance.
2. "Match my system" is the very first switch, at the top of Appearance. Turn it on.
3. Change the look here:
     star-settings set accent mint
     star-settings set stars drifting
   (plasma-accent does nothing here. It has a script of its own: tools/try-plasma.sh in firmament.)

Type "exit" to close the test browser and the service.
TEXT
XDG_RUNTIME_DIR=$dir/run XDG_CONFIG_HOME=$dir/config PATH=$settings:$PATH \
    bash --rcfile <(echo "PS1='(try) \$ '") -i || true
echo "Closed. To remove what was tried: rm -r $dir"
