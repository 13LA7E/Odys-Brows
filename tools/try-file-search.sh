#!/usr/bin/env bash
# Try the file search (S-02) on your real drives: starts star-index and opens a browser with a
# profile of its own. Nothing is installed, and "exit" ends both. Your own browser can stay open.
#
#   bash tools/try-file-search.sh
#
# star-index has to read all folders, so it needs your password once (sudo). It runs as a service
# of systemd with the same limits as the package: no network, and it can not write to your drives.
# The list of your files is only in its memory, never on a disk, and nothing here logs a name.
# It ends when this script does, however that happens.
#
# Needs this program (cargo build) and star-index (STAR_INDEX_PROJECT, else ~/Projects/firmament:
# cargo build --release --bins --examples).
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
project=${STAR_INDEX_PROJECT:-$HOME/Projects/firmament}
index=$project/target/release
unit=star-index-try
socket=/run/$unit/socket
for program in "$index"/{star-indexd,star-index,examples/ask} "$root/target/debug/constellations"; do
    [[ -x $program ]] || { echo "Not built: $program" >&2; exit 1; }
done
grep -q -- --memory-only "$index/star-indexd" || { echo "Too old, build it again: $index/star-indexd" >&2; exit 1; }
if systemctl is-active --quiet $unit; then echo "This is already open in another window." >&2; exit 1; fi

dir=$root/target/try-files
run=$(mktemp -d "$XDG_RUNTIME_DIR/$unit.XXXX")
[[ $(stat -f -c %T "$run") == tmpfs ]] || { rmdir "$run"; echo "$XDG_RUNTIME_DIR is not in memory" >&2; exit 1; }
mkdir -p "$dir"/browser/{cache,downloads} "$run/bin"
: >"$run/log"
# The service reads from this pipe, and ends as soon as nobody holds the other end any more: also
# when this window is closed or the script is killed. Nothing else that starts here may keep it (8>&-).
mkfifo "$run/alive"
exec 8<>"$run/alive"
browser=

memory() { # RssAnon or VmHWM of both processes together, in MB
    local cgroup process sum=0
    cgroup=/sys/fs/cgroup$(systemctl show -P ControlGroup $unit)
    while read -r process; do
        [[ $(cat "/proc/$process/comm") == star-indexd ]] || continue
        sum=$((sum + $(awk -v what="$1:" '$1 == what {print $2}' "/proc/$process/status")))
    done <"$cgroup/cgroup.procs"
    echo $(((sum + 512) / 1024))
}
thousands() { sed -E ':a; s/([0-9])([0-9]{3})($|,)/\1,\2\3/; ta' <<<"$1"; }

leave() {
    trap '' INT TERM HUP PIPE
    set +e
    if [[ $browser ]]; then
        # The browser and its private windows are a group of their own.
        kill -TERM -- "-$browser" 2>/dev/null
        for _ in {1..50}; do kill -0 -- "-$browser" 2>/dev/null || break; sleep 0.1; done
        kill -KILL -- "-$browser" 2>/dev/null
    fi
    exec 8>&-
    for _ in {1..100}; do systemctl is-active --quiet $unit || break; sleep 0.1; done
    rm -rf "${run:?}"
    if systemctl is-active --quiet $unit; then
        echo "star-index is still running. To stop it: sudo systemctl stop $unit"
    else
        echo "Closed: neither the test browser nor star-index is running, and the list of your files is gone."
    fi
    echo "Undo: only the test browser's own profile is left. To remove it: rm -r $dir"
}
trap leave EXIT
trap 'exit 1' INT TERM HUP

cat <<TEXT
This starts star-index on your real drives, to try the file search.

It needs your password now, because it has to read all folders. With sudo, one thing is started:
  $index/star-indexd --memory-only
as the service "$unit", without network and without the right to write to your drives. The list
of your files stays in memory and is never saved. Type "exit" at the end and everything stops.

TEXT
read -rp "Press Enter to go on, or Ctrl+C to leave: "

# The limits of the package, from its own file. Its folders are left out: nothing is to be saved.
limits=()
while IFS= read -r line; do limits+=(-p "$line"); done < <(
    sed -n '/^\[Service\]/,/^\[Install\]/p' "$project/packaging/star-index.service" | grep -E '^[A-Z][A-Za-z]*=' |
        grep -vE '^(Type|ExecStart|Restart|RestartSec|StateDirectory|StateDirectoryMode|RuntimeDirectory)=')
[[ ${#limits[@]} -gt 15 ]] || { echo "The limits are missing in $project/packaging/star-index.service" >&2; exit 1; }
# Neither in the swap space nor in a crash report.
sudo systemd-run --quiet --collect --unit=$unit --description="File search, a trial" --service-type=exec \
    "${limits[@]}" -p RuntimeDirectory=$unit -p MemorySwapMax=0 -p LimitCORE=0 \
    -p StandardInput="file:$run/alive" -p StandardOutput=null -p StandardError="append:$run/log" \
    /usr/bin/bash -c 'exec 3<&0; "$@" </dev/null 3<&- & service=$!
        { cat <&3 >/dev/null; kill $service; } & wait $service' \
    - "$index/star-indexd" --memory-only --socket "$socket"

echo "Looking at your drives for the first time..."
until grep -q 'unreadable folders, ' "$run/log"; do
    systemctl is-active --quiet $unit || { echo "star-index has ended:" >&2; cat "$run/log" >&2; exit 1; }
    sleep 0.1
done
first=$(grep -m1 'unreadable folders, ' "$run/log")
files=$(thousands "${first%% files*}")
seconds=${first##*, }
sleep 1
echo "Ready: $files files in $seconds."
if grep -q 'can not be watched' "$run/log"; then echo "Changes on $(grep -c 'can not be watched' "$run/log") of your drives are not noticed."; fi

# What you open from the test browser gets your own settings back, and stays open afterwards.
{
    echo '#!/usr/bin/env bash'
    for name in PATH LD_LIBRARY_PATH DBUS_SESSION_BUS_ADDRESS XDG_{CONFIG,DATA,CACHE}_HOME XDG_DOWNLOAD_DIR; do
        if [[ ${!name+x} ]]; then printf 'export %s=%q\n' "$name" "${!name}"; else echo "unset $name"; fi
    done
    echo 'unset CONSTELLATIONS_TEST_LABEL CONSTELLATIONS_STAR_INDEX'
    echo 'exec setsid "${0##*/}" "$@" >/dev/null 2>&1'
} >"$run/bin/xdg-open"
chmod +x "$run/bin/xdg-open"
cp "$run/bin/xdg-open" "$run/bin/dbus-send"
# Without fetching Widevine, for films: its hidden window takes the focus away while you type.
# By folder and not with --profile-dir, so that a private window opened from it is in there too.
env XDG_CONFIG_HOME="$dir/browser" XDG_DATA_HOME="$dir/browser" XDG_CACHE_HOME="$dir/browser/cache" \
    XDG_DOWNLOAD_DIR="$dir/browser/downloads" DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent PATH="$run/bin:$PATH" \
    CONSTELLATIONS_TEST_LABEL=1 CONSTELLATIONS_STAR_INDEX="$socket" \
    setsid bash "$root/tools/run-dev.sh" --window=normal --no-widevine-download >"$run/browser.log" 2>&1 8>&- &
browser=$!

cat <<'TEXT'

A test browser opens. It says "Test browser" at the top and TEST at the left, in amber. Your own
browser does not.

1. In the test browser, press Ctrl+L and type a colon and a part of a name:   :invoice
2. Enter opens a file with your usual program. Programs and scripts are asked about first.
3. You can search here too:
     star-index search invoice --ext pdf
Not looked into: caches, the trash, snapshots, and folders named build, target or node_modules.

Type "exit" to see the numbers and to stop everything.
TEXT
# Without a history file: what you search for is not kept either.
PATH=$index:$PATH bash --rcfile <(
    printf 'unset HISTFILE\nPS1="(try) \\$ "\nstar-index() { command star-index --socket %q "$@"; }\n' "$socket") -i 8>&- || true

systemctl is-active --quiet $unit || { echo "star-index has ended before." >&2; exit 1; }
now=$(memory RssAnon) most=$(memory VmHWM)
echo "Measuring the search speed, about 10 seconds..."
# Types some common words, letter by letter, and prints only the times.
speed=$("$index/examples/ask" --socket "$socket" --pause 34 --limit 10 | sed 's/ (.*//')
cat <<TEXT

Files:         $files, and $(thousands "$(sed -E 's/.* files, ([0-9]+) folders.*/\1/' <<<"$first")") folders
First scan:    $seconds
Memory:        $now MB, at most $most MB
Search speed:  $speed

TEXT
