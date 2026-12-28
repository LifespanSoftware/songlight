#!/bin/bash
# Puts SongLight Box into Raspberry Pi OS Lite, ready to write to a memory card.
#   image.sh <raspios lite arm64 .img.xz> <folder with songlight-box-aarch64 and SHA256SUMS.txt> <result .img.xz>
# Needs root, to mount the image.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
root="$work/root"
clean() { umount "$root" 2> /dev/null || true; rm -rf "$work"; }
trap clean EXIT

xz -dkc "$1" > "$work/pi.img"
read -r start size < <(sfdisk -d "$work/pi.img" | sed -n 's/.*img2 : start= *\([0-9]*\), size= *\([0-9]*\).*/\1 \2/p')
mkdir "$root"
mount -o "loop,offset=$((start * 512)),sizelimit=$((size * 512))" "$work/pi.img" "$root"

folder=$(cd "$2" && pwd)
ROOT="$root" ARCH=aarch64 SONGLIGHT_FROM="file://$folder" bash "$here/install.sh"

ROOT="$root" bash "$here/wifi.sh"

echo songlight > "$root/etc/hostname"
sed -i 's/raspberrypi/songlight/' "$root/etc/hosts"
# No sign-in is made, so nobody can sign in. Someone who wants to can still add userconf.txt
# and ssh to the card, as Raspberry Pi explains.
touch "$root/etc/cloud/cloud-init.disabled"
mkdir -p "$root/etc/systemd/system/userconfig.service.d"
printf '[Unit]\nConditionPathExists=|/boot/firmware/userconf\nConditionPathExists=|/boot/firmware/userconf.txt\n' > "$root/etc/systemd/system/userconfig.service.d/songlight.conf"
# Fewer writes, so pulling the plug is safer.
systemctl --root="$root" disable --quiet apt-daily.timer apt-daily-upgrade.timer man-db.timer

umount "$root"
e2fsck -fn "$work/pi.img?offset=$((start * 512))" > /dev/null || { echo "The image is damaged" >&2; exit 1; }
xz -T0 -c "$work/pi.img" > "$3"
