#!/usr/bin/env bash
# Clippy for Windows on a Linux computer, in half a minute, before GitHub needs an hour for it. It checks a copy
# and links nothing: the C compiler and the engine's build step are empty stand-ins. Needs `rustup target add
# x86_64-pc-windows-gnu` once. The real check stays tools/check.ps1 on Windows.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd); d=$repo/target/windows-here; mkdir -p "$d/src"
cat > "$d/cc" <<'CC'
#!/usr/bin/env bash
for ((i=1;i<=$#;i++)); do [ "${!i}" = "-o" ] && { j=$((i+1)); : > "${!j}"; }; done
for a in "$@"; do case "$a" in *.a) : > "$a";; esac; done
exit 0
CC
chmod +x "$d/cc"
version=$(grep -A1 '^name = "cef-dll-sys"' "$repo/Cargo.lock" | sed -n 's/^version = "\(.*\)"/\1/p')
if [ ! -d "$d/cef-$version" ]; then
  cp -a "$(ls -d ~/.cargo/registry/src/*/cef-dll-sys-"$version" | head -1)" "$d/cef-$version"
  echo 'fn main() {}' > "$d/cef-$version/build.rs"
fi
rsync -a --delete --exclude /target --exclude .git --exclude /out --exclude /android/build --exclude /android/app/build --exclude /design/png "$repo/" "$d/src/"
cd "$d/src"
export CC_x86_64_pc_windows_gnu=$d/cc CXX_x86_64_pc_windows_gnu=$d/cc AR_x86_64_pc_windows_gnu=$d/cc CARGO_TARGET_DIR=$d/target
exec cargo clippy --config "patch.crates-io.cef-dll-sys.path='$d/cef-$version'" --target x86_64-pc-windows-gnu --all-targets -- -D warnings
