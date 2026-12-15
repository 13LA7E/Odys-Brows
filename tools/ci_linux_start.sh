#!/usr/bin/env bash
# L-23: on a machine with a virtual display (CI: `xvfb-run -a bash tools/ci_linux_start.sh`), run the
# program's own self-tests and start it for real, with Chromium's sandbox on. Uses the debug
# build that `tools/check.sh` has just made.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=installer/linux_runtime.sh
source "$root/tools/installer/linux_runtime.sh"
# `cargo test` (check.sh) builds test programs, not the program itself.
(cd "$root" && cargo build -p shell --bin constellations)
exe="$root/target/debug/constellations"
export LD_LIBRARY_PATH="$(linux_cef_dir "$root" debug)"
# A virtual display has no graphics device: draw in software.
extra=()
[[ -e /dev/dri ]] || extra=(--disable-gpu)

echo "=== engine self-test ==="
timeout 120 "$exe" --engine-selftest "${extra[@]}"
echo "=== UI bridge self-test ==="
timeout 120 "$exe" --ipc-selftest "${extra[@]}"
echo "=== start the program ==="
python3 "$root/tools/installer/start_check.py" "$exe" -- "${extra[@]}"
