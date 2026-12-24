#!/usr/bin/env bash
# Linux: how fast our downloader is on a 1 Gbps line with a delay of 40 ms, simulated inside this
# computer in a network of its own (nothing leaves it). Needs node, openssl and curl.
#   cargo build --release -p segdl --example speed && bash tools/speed/run.sh [program] [megabytes]
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ "${1:-}" != --inside ]]; then
    exec unshare -Urn bash "$0" --inside "$(realpath "${1:-$here/../../target/release/examples/speed}")" "${2:-600}"
fi
program="$2" size="$3"
work="$(mktemp -d /dev/shm/speed-XXXX)"
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$work"' EXIT
ip link set lo up mtu 1500
ethtool -K lo tso off gso off gro off 2>/dev/null || true
tc qdisc add dev lo root netem delay 20ms rate 1gbit limit 20000
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=localhost -addext 'subjectAltName=DNS:localhost' \
    -keyout "$work/key.pem" -out "$work/cert.pem" 2>/dev/null
[[ -n "${STEPS:-}" ]] || unset STEPS
export SSL_CERT_FILE="$work/cert.pem"
node "$here/server.js" "$work" "$size" &
sleep 0.7
for kind in "8441 plain HTTP/1.1" "8442 HTTP/2" "8443 at most 60 Mbps for each connection"; do
    url="https://localhost:${kind%% *}/file.bin"
    echo "== ${kind#* }"
    curl -s --max-time 6 -o /dev/null -w '%{speed_download}' "$url" | awk '{printf "  one connection (curl): %.0f Mbps\n", $1 * 8 / 1e6}' || true
    printf '  ours: '
    timeout 40 "$program" "$url" "$work/out" | tail -n 1
    rm -f "$work"/out*
done
