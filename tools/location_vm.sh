#!/usr/bin/env bash
# G-02: the real GeoClue and the real location portal on a whole Plasma, on Fedora 45 or CachyOS in a
# virtual machine, with a made-up place from a file. The machine has no network and sees only this
# folder, read-only. Needs the disks of tools/plasma-vm.sh of the project firmament (run that first) and
# the packages in its target/location/{arch,fedora}. Nothing is installed on this computer. The browser
# in out/vm-app is the published program with our own build and ui/ in it.
#
#   bash tools/location_vm.sh fedora|arch
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
if [[ "${1:-}" == --inside ]]; then
    exec 2>&1
    here=$(</run/test/browser); id=$(id -u alice); step=$(cat /var/location-step 2>/dev/null || echo 0)
    desk() {
        runuser -u alice -- env -i HOME=/home/alice USER=alice PATH=/usr/bin LANG=C.UTF-8 XDG_RUNTIME_DIR="/run/user/$id" \
            DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$id/bus" timeout 100 systemd-run --user --wait --pipe --quiet --collect "$@"
    }
    mkdir -p "$here" /run/packages
    mount -t 9p -o trans=virtio,version=9p2000.L,ro,msize=1048576,cache=loose browser "$here"
    mount -t 9p -o trans=virtio,version=9p2000.L,ro packages /run/packages
    for _ in {1..90}; do desk true >/dev/null 2>&1 && desk systemctl --user is-active --quiet plasma-plasmashell && break; sleep 1; done; sleep 5
    # Plasma's first start of its password store would ask for a password, and the browser would wait.
    desk bash -c 'printf "[Wallet]\nEnabled=false\nFirst Use=false\n" >~/.config/kwalletrc; pkill kwalletd6; pkill ksecretd; true'
    probe() { desk python3 "$here/tools/live_check/location_probe.py" "$1" || echo "$1: no answer ($?)"; }
    agent() { pgrep -af 'demos/agent' || echo "no GeoClue agent runs in the session"; }
    case $step in
    0)
        # Two numbers, metres above the sea, metres it may be off.
        printf '10.5\n20.25\n0\n37\n' >/etc/geolocation; chmod 644 /etc/geolocation
        echo "== as installed"; agent; probe portal
        if [[ -e /etc/arch-release ]]; then
            cp /run/packages/*.zst /tmp/   # their signatures were checked when they were fetched
            pacman --noconfirm -U /tmp/*.zst >/tmp/o 2>&1 || tail /tmp/o
        else rpm -U --nosignature --replacepkgs /run/packages/*.rpm >/tmp/o 2>&1 || tail /tmp/o; fi
        id geoclue; echo "== GeoClue is there now, before logging in again"; agent; probe portal
        echo 1 >/var/location-step; sync; systemctl reboot; sleep 60 ;;
    1)
        echo "== after logging in again"; agent
        probe portal; probe portal; probe direct; probe browser
        echo "== the agent is stopped"; pkill -f demos/agent; sleep 1; probe browser; probe direct
        journalctl -b --no-pager -o cat -u geoclue | tail -8
        journalctl -b --no-pager -o cat | grep -E 'avc: +denied' | grep -i -E 'geoclue|portal' | head -5
        echo "RESULT" ;;
    esac
    exit
fi
system=${1:?fedora or arch}; vms=${FIRMAMENT:-$HOME/Projects/firmament}/target
from=$vms/plasma-vm; [[ $system == fedora ]] || from=$vms/plasma-vm-arch
vm=$vms/location/$system-vm; mkdir -p "$vm" "$vm/in"
# AGAIN=1: the machine as it was left, with GeoClue and logged in again.
[[ -n "${AGAIN:-}" ]] || cp --reflink=auto "$from/disk" "$vm/disk"
cp "$0" "$vm/in/plasma-test.sh"; sed -i '2iset -- --inside' "$vm/in/plasma-test.sh"
printf '%s\n' "$PWD" >"$vm/in/browser"
tar -C "$vm/in" -cf "$vm/test" .; truncate -s %64K "$vm/test"
: >"$vm/log"
for _ in 1 2 3; do
    timeout 280 qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 4G -nodefaults -no-reboot -display none -serial stdio -nic none -device VGA \
        -kernel "$from/vmlinuz" -append "console=ttyS0 root=/dev/vda rootfstype=btrfs rw quiet loglevel=3 panic=-1 enforcing=1 systemd.show_status=no part=restart" \
        -drive "file=$vm/disk,format=raw,if=virtio" -drive "file=$vm/test,format=raw,if=virtio,readonly=on" \
        -virtfs "local,path=$PWD,mount_tag=browser,security_model=none,readonly=on" \
        -virtfs "local,path=$vms/location/$system,mount_tag=packages,security_model=none,readonly=on" </dev/null 2>&1 | tr -d '\r' | sed -u "s/^/$system: /" | tee -a "$vm/log"
    ! grep -q RESULT "$vm/log" || exit 0
done
exit 1
