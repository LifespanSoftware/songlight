#!/bin/bash
# Makes a small Proxmox container that runs SongLight Box, with the USB DMX adapter passed
# through to it. Run it in the shell of the Proxmox server the adapter is plugged into:
#   bash -c "$(curl -fsSL https://github.com/LifespanSoftware/songlight/releases/latest/download/songlight-box-proxmox.sh)"
# To choose for yourself, put any of these before it: ID=120 STORAGE=local-lvm BRIDGE=vmbr0
# TEMPLATES=local ADDRESS=192.168.1.50/24 GATEWAY=192.168.1.1
set -euo pipefail

fail() { echo "Stopped: $*" >&2; exit 1; }

[ "$(id -u)" = 0 ] || fail "run this as root."
command -v pct > /dev/null || fail "this only works on a Proxmox server."
version=$(pveversion | sed 's|^pve-manager/\([0-9.]*\).*|\1|')
[ "$(printf '%s\n8.2\n' "$version" | sort -V | head -1)" = 8.2 ] || fail "this needs Proxmox 8.2 or later, and this is $version."

id="${ID:-$(pvesh get /cluster/nextid)}"
bridge="${BRIDGE:-vmbr0}"
first() { pvesm status --content "$1" | awk 'NR > 1 && $3 == "active" { print $1 }' | { grep -m1 -x "$2" || true; }; }
any() { pvesm status --content "$1" | awk 'NR > 1 && $3 == "active" { print $1; exit }'; }
storage="${STORAGE:-$(first rootdir local-lvm)}"
storage="${storage:-$(any rootdir)}"
templates="${TEMPLATES:-$(first vztmpl local)}"
templates="${templates:-$(any vztmpl)}"
[ -n "$storage" ] || fail "no storage here can hold containers. Allow it under Datacenter, Storage."
[ -n "$templates" ] || fail "no storage here can hold container templates. Allow it under Datacenter, Storage."
[ -e "/sys/class/net/$bridge" ] || fail "there is no network bridge called $bridge. Put BRIDGE=name before the command."
net="name=eth0,bridge=$bridge,ip=${ADDRESS:-dhcp}${GATEWAY:+,gw=$GATEWAY}"

echo "Making container $id on $storage"

# These stand for the first four USB adapters, whether or not one is plugged in. The
# container keeps working when the adapter is unplugged and put back, and starts without it.
cat > /etc/tmpfiles.d/songlight.conf << 'END'
# SongLight Box: USB DMX adapters for its container.
d /dev/songlight 0755 root root -
c /dev/songlight/ttyUSB0 0600 root root - 188:0
c /dev/songlight/ttyUSB1 0600 root root - 188:1
c /dev/songlight/ttyUSB2 0600 root root - 188:2
c /dev/songlight/ttyUSB3 0600 root root - 188:3
END
systemd-tmpfiles --create /etc/tmpfiles.d/songlight.conf
devices=()
# 20 is Debian's group for serial ports.
for n in 0 1 2 3; do devices+=("--dev$n" "/dev/songlight/ttyUSB$n,gid=20,mode=0660"); done

template=$(pveam list "$templates" | awk '/debian-13-standard.*amd64/ { print $1 }' | sort -V | tail -1)
if [ -z "$template" ]; then
  echo "Downloading Debian"
  pveam update > /dev/null || true
  name=$(pveam available --section system | awk '$2 ~ /^debian-13-standard.*amd64/ { print $2 }' | sort -V | tail -1)
  [ -n "$name" ] || fail "Proxmox has no Debian 13 template to download."
  pveam download "$templates" "$name" > /dev/null || fail "Debian could not be downloaded."
  template="$templates:vztmpl/$name"
fi

pct create "$id" "$template" --hostname songlight --unprivileged 1 --features nesting=1 --cores 1 --memory 512 --swap 0 \
  --rootfs "$storage:2" --net0 "$net" --onboot 1 --timezone host "${devices[@]}" \
  --description "SongLight Box: runs the DMX lights. https://github.com/LifespanSoftware/songlight" > /dev/null
undo() { echo "Container $id was left as it is, so you can look into it. To remove it: pct stop $id; pct destroy $id" >&2; }
trap undo ERR
pct start "$id"

echo "Waiting for its network"
address=""
for _ in $(seq 45); do
  address=$(pct exec "$id" -- hostname -I 2> /dev/null | tr ' ' '\n' | grep -m1 -E '^[0-9.]+$' || true)
  [ -n "$address" ] && break
  sleep 1
done
[ -n "$address" ] || { undo; fail "the container got no network address. If your network has no DHCP, put ADDRESS=192.168.1.50/24 GATEWAY=192.168.1.1 before the command, with your own numbers."; }

from="${SONGLIGHT_FROM:-https://github.com/LifespanSoftware/songlight/releases/latest/download}"
tmp=$(mktemp -d)
curl -fsSL --retry 3 -o "$tmp/install.sh" "$from/songlight-box-install.sh" || { undo; fail "SongLight Box could not be downloaded."; }
pct push "$id" "$tmp/install.sh" /root/install.sh
rm -rf "$tmp"
pct exec "$id" -- env ${SONGLIGHT_FROM:+SONGLIGHT_FROM="$SONGLIGHT_FROM"} bash /root/install.sh
pct exec "$id" -- rm /root/install.sh
trap - ERR

if ! grep -qsi 0403 /sys/bus/usb/devices/*/idVendor; then
  echo "No USB DMX adapter is plugged into this server yet. Plug it in and SongLight Box will find it."
elif ! compgen -G "/sys/class/tty/ttyUSB*" > /dev/null; then
  echo "The USB adapter is here, but something else is using it. Check no other VM has it under Hardware."
fi
