#!/usr/bin/env bash
# Linux: runs live checks side by side, although they all use the same fixed ports. Each one gets network,
# process and mount spaces of its own, so nothing it leaves behind can disturb the next.
#   bash tools/live_check/linux_isolated.sh <out folder> <checks at once> <check>...
# No internet in there: update_github, shields_blocking, linux_drm, linux_folders, linux_webstore and widevine_auto need it, run
# those on their own. The result lines are in <out folder>/_list, the logs beside it.
set -u
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ "${1:-}" == --inside ]]; then
    ip link set lo up && mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix || exit 1
    # This check shows the computer's address in the home network; in here there is none.
    [[ $2 != devices ]] || ip addr add 10.77.0.5/32 dev lo
    # The virtual screen's socket is named after its process number, which is the same in every space.
    # The real sound server is out of reach too: host.py starts one for each check.
    mount -t tmpfs -o mode=0700 tmpfs /mnt && export XDG_RUNTIME_DIR=/mnt
    exec setpriv --inh-caps=-all --ambient-caps=-all python3 "$here/$2.py"
fi
if [[ "${1:-}" == --one ]]; then
    out="$2" t="$3" start=$SECONDS
    timeout 200 unshare -Unmp --fork --kill-child --mount-proc --map-current-user --keep-caps \
        bash "$0" --inside "$t" </dev/null > "$out/$t.log" 2>&1
    echo "$t exit=$? fails=$(grep -c '^FAIL' "$out/$t.log") $((SECONDS - start))s $(grep -iE 'passed|SUMMARY' "$out/$t.log" | tail -n 1)" >> "$out/_list"
    exit 0
fi
[[ $# -ge 3 ]] || { sed -n '2,7p' "$0"; exit 2; }
out="$(realpath -m "$1")" at_once="$2"; shift 2
mkdir -p "$out"; : > "$out/_list"
printf '%s\n' "$@" | xargs -P "$at_once" -I{} bash "$0" --one "$out" {}
grep -v 'exit=0 fails=0' "$out/_list"
echo "$(grep -c 'exit=0 fails=0' "$out/_list") of $# passed"
[[ "$(grep -c 'exit=0 fails=0' "$out/_list")" -eq $# ]]
