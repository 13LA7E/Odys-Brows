#!/usr/bin/env bash
# Linux: one large download in the real browser on a simulated 1 Gbps line with a delay of 40 ms, first
# with the engine's own single connection, then with ours. Nothing leaves this computer.
#   cargo build --release -p shell && bash tools/speed/browser.sh [megabytes]
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ "${1:-}" != --inside ]]; then
    exec unshare -Unmp --fork --kill-child --mount-proc --map-current-user --keep-caps bash "$0" --inside "${1:-600}"
fi
ip link set lo up mtu 1500
ethtool -K lo tso off gso off gro off 2>/dev/null || true
mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix
mount -t tmpfs -o mode=0700 tmpfs /mnt && export XDG_RUNTIME_DIR=/mnt
tc qdisc add dev lo root netem delay 20ms rate 1gbit limit 20000
export CONSTELLATIONS_EXE="${CONSTELLATIONS_EXE:-$here/../../target/release/constellations}"
node "$here/server.js" - "$2" &
exec setpriv --inh-caps=-all --ambient-caps=-all python3 "$here/browser.py" "$2"
