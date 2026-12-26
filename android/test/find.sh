#!/usr/bin/env bash
# The phone's code looks for a computer whose address changed (M-03a): both in closed-off networks of their own,
# joined by a virtual cable. Needs no root and touches no real network. Linux only.
#   . ~/android-build/env.sh; (cd android && gradle :app:testX64DebugUnitTest); cargo build -p sync --example listen; bash android/test/find.sh
set -euo pipefail
ME=$(realpath "$0"); cd "$(dirname "$ME")/../.."
if [ -z "${INSIDE:-}" ]; then INSIDE=1 exec unshare -Urnm bash "$ME"; fi
find_jar() { find "${GRADLE_USER_HOME:-$HOME/android-build/gradle-home}/caches" -name "$1" | sort | tail -1; }
C=$PWD/android/app/build/intermediates/built_in_kotlinc
CP=$C/x64Debug/compileX64DebugKotlin/classes:$C/x64DebugUnitTest/compileX64DebugUnitTestKotlin/classes:$(find_jar 'kotlin-stdlib-2*.jar'):$(find_jar junit-4.13.2.jar):$(find_jar hamcrest-core-1.3.jar):$(find "${GRADLE_USER_HOME:-$HOME/android-build/gradle-home}"/caches/*/transforms -name android.jar | head -1)
KEY=$(head -c 32 /dev/urandom | base64 -w0 | tr '+/' '-_' | tr -d =)
JAVA=$(command -v java)
mount -t tmpfs tmpfs /run; mkdir -p /run/netns
ip netns add phone
ip link add desk type veth peer name wlan netns phone
ip addr add 192.168.77.23/24 brd + dev desk; ip link set desk up; ip link set lo up
ip -n phone addr add 192.168.77.40/24 brd + dev wlan; ip -n phone link set wlan up; ip -n phone link set lo up
D=$(mktemp -d); trap 'kill $L 2>/dev/null || true; rm -rf "$D"' EXIT
target/debug/examples/listen "$D" "$KEY" 47815 & L=$!
sleep 1
(cd android/app && SYNC_AT=192.168.77.23 SYNC_FIND=$KEY ip netns exec phone "$JAVA" -cp "$CP" org.junit.runner.JUnitCore browser.constellations.LinkTest)
