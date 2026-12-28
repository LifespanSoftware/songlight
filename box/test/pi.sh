#!/bin/bash
# Starts the Raspberry Pi image in a container on an ARM computer and looks at its page.
set -euo pipefail
work=$(mktemp -d)
xz -dkc "$1" > "$work/pi.img"
read -r start size < <(sfdisk -d "$work/pi.img" | sed -n 's/.*img2 : start= *\([0-9]*\), size= *\([0-9]*\).*/\1 \2/p')
mkdir "$work/root"
mount -o "loop,offset=$((start * 512)),sizelimit=$((size * 512))" "$work/pi.img" "$work/root"
touch "$work/log"
systemd-nspawn --quiet --boot --private-network --network-veth --machine=pi -D "$work/root" > "$work/log" 2>&1 &
inside() { systemd-run --quiet --wait --pipe --machine=pi "$@"; }
ok() { echo "ok    $1"; }
for _ in $(seq 60); do inside /usr/bin/systemctl is-active songlight-box.service > /dev/null 2>&1 && break; sleep 1; done
sleep 6
bad() { echo "FAIL  $1"; tail -20 "$work/log"; inside /usr/bin/journalctl --no-pager -n 60 -u songlight-box -u NetworkManager -u polkit || true; exit 1; }
inside /usr/bin/curl -fsS http://127.0.0.1/ | grep -q 'SongLight Box' || bad "shows the setup page"
ok "shows the setup page"
inside /usr/bin/curl -fsS http://127.0.0.1/state | grep -q '"name":"SongLight Box","new":true' || bad "is new, and called SongLight Box"
ok "is new, and called SongLight Box"
[ "$(inside /usr/bin/systemctl show -p User -p NRestarts --value songlight-box | tr '\n' ' ')" = "0 songlight " ] ||
  [ "$(inside /usr/bin/systemctl show -p User -p NRestarts --value songlight-box | sort | tr '\n' ' ')" = "0 songlight " ] || bad "runs as its own user and stays up"
ok "runs as its own user and stays up"
inside /usr/bin/id songlight | grep -q dialout || bad "may use serial ports"
ok "may use serial ports"
inside /usr/bin/setpriv --reuid songlight --regid songlight --init-groups /usr/bin/nmcli general permissions | grep -q 'NetworkManager.network-control.*yes' || bad "may choose the Wi-Fi"
ok "may choose the Wi-Fi"
inside /usr/bin/nmcli -t -f NAME connection show | grep -qx songlight-own || bad "has its own Wi-Fi ready"
ok "has its own Wi-Fi ready"
inside /usr/bin/hostname | grep -qx songlight || bad "is called songlight on the network"
ok "is called songlight on the network"
machinectl poweroff pi; wait || true
umount "$work/root"; rm -rf "$work"
