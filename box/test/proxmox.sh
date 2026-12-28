#!/bin/bash
# Makes the container on a real Proxmox server, in a virtual machine, with a pretend USB
# adapter that has the same chip as most DMX cables. Everything it sends lands in a file.
set -euo pipefail
cd "$(dirname "$0")/../.."
. box/test/vm.sh
start_vm pve -netdev user,id=n1,net=10.0.3.0/24 -device virtio-net-pci,netdev=n1,mac=52:54:00:00:00:02 \
  -chardev "file,id=dmx,path=$work/dmx" -device qemu-xhci,id=usb
plug() { qemu 'device_add usb-serial,chardev=dmx,id=adapter,bus=usb.0'; }
in_vm bash -s > "$work/pve.log" 2>&1 << 'END' || { tail -30 "$work/pve.log"; exit 1; }
set -e
export DEBIAN_FRONTEND=noninteractive
echo "127.0.0.1 localhost" > /etc/hosts
echo "$(hostname -I | cut -d' ' -f1) pve.test pve" >> /etc/hosts
wget -qO /usr/share/keyrings/proxmox-archive-keyring.gpg https://enterprise.proxmox.com/debian/proxmox-archive-keyring-trixie.gpg
echo "deb [signed-by=/usr/share/keyrings/proxmox-archive-keyring.gpg] http://download.proxmox.com/debian/pve trixie pve-no-subscription" > /etc/apt/sources.list.d/pve.list
apt-get update -q
printf "postfix postfix/main_mailer_type select No configuration\ngrub-pc grub-pc/install_devices multiselect /dev/vda\n" | debconf-set-selections
apt-get install -yq proxmox-ve postfix chrony
rm -f /etc/apt/sources.list.d/pve-enterprise.*
second=$(basename "$(dirname "$(grep -l 52:54:00:00:00:02 /sys/class/net/*/address)")")
cat > /etc/systemd/system/bridge.service << IN
[Unit]
Before=pve-guests.service
After=network.target
[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/bin/sh -c 'ip link add vmbr0 type bridge; ip link set $second master vmbr0; ip link set $second up; ip addr add 10.0.3.200/24 dev vmbr0; ip link set vmbr0 up'
[Install]
WantedBy=multi-user.target
IN
systemctl enable bridge.service
END
in_vm reboot || true
sleep 15
wait_for_vm
in_vm 'for _ in $(seq 60); do pvesh get /version > /dev/null 2>&1 && break; sleep 2; done; pveversion; uname -r'
to_vm box/out /root/box
in_vm "sed -i 's/$/\r/' /root/box/SHA256SUMS.txt" # as the Windows PC that makes the release may write it
echo "--- What people see"
in_vm 'SONGLIGHT_FROM=http://10.0.3.200:8000 bash -c "cd /root/box; python3 -m http.server 8000 > /dev/null 2>&1 & sleep 1; bash /root/box/songlight-box-proxmox.sh; kill \$!"' | tee "$work/said"
echo "---"
grep -q 'No USB DMX adapter' "$work/said" && ok "says no adapter is plugged in yet"
id=$(in_vm "pct list | awk '/songlight/ { print \$1 }'")
address=$(grep -oE 'http://10[0-9.]+' "$work/said")
in_vm "pct config $id" | grep -q 'unprivileged: 1' && ok "the container is unprivileged"

in_vm "curl -fsS -c /root/c -H 'X-SongLight: 1' -d '{\"do\":\"open\",\"pin\":\"2468\"}' $address/do" > /dev/null
state() { in_vm "curl -fsS -b /root/c $address/state"; }
size() { stat -c %s "$work/dmx" 2> /dev/null || echo 0; }
bad() { echo "FAIL  $1"; state || true; in_vm "ls -lR /dev/songlight; ls -l /dev/ttyUSB*; pct config $id; pct exec $id -- ls -l /dev/songlight /dev/ttyUSB0; pct exec $id -- journalctl -u songlight-box -n 30 --no-pager; dmesg | tail -20" || true; exit 1; }
sending() { # what: the adapter is used and DMX arrives, at about 40 frames of 513 a second
  for _ in $(seq 40); do state | grep -q '"using":true' && break; sleep 1; done
  sleep 3
  local a b
  a=$(size); sleep 5; b=$(size)
  local fps=$(((b - a) / 513 / 5))
  [ "$fps" -ge 25 ] || bad "$1 ($fps frames a second)"
  ok "$1 ($fps frames a second)"
}
plug; sending "finds an adapter plugged in later, and sends DMX"
state | grep -o '"ports":\[[^]]*\]'
in_vm "curl -fsS -b /root/c -H 'X-SongLight: 1' -d '{\"do\":\"row\",\"count\":2,\"kind\":0}' $address/do; curl -fsS -b /root/c -H 'X-SongLight: 1' -d '{\"do\":\"test\",\"light\":1}' $address/do" > /dev/null
sleep 0.6
python3 - "$work/dmx" << 'END' || bad "the light being tested is white"
import sys
d = open(sys.argv[1], 'rb').read()[-513 * 60:]
# It fades up, so nearly white will do. The first light goes dark, and nothing else is on.
sys.exit(not any(d[i] == 0 and max(d[i + 1:i + 4]) < 40 and min(d[i + 4:i + 7]) > 225 and not any(d[i + 7:i + 513])
                 for i in range(len(d) - 513)))
END
ok "the light being tested is white"
qemu 'device_del adapter'; sleep 5
state | grep -q '"using":true' && bad "notices it was unplugged"; ok "notices it was unplugged"
plug; sending "carries on when it's plugged back in"

in_vm "pct exec $id -- systemctl restart songlight-box"; sending "and after restarting"
in_vm "pct exec $id -- systemctl start songlight-box-update.service; pct exec $id -- systemctl show -p Result songlight-box-update.service" | grep -q success && ok "looks for updates"
qemu 'device_del adapter'; sleep 2
in_vm reboot || true
sleep 15
wait_for_vm
for _ in $(seq 60); do in_vm "curl -fsS -m 2 $address/state" > /dev/null 2>&1 && break; sleep 2; done
in_vm "curl -fsS $address/state" | grep -q '"new":false' || bad "starts with the server, without an adapter, and keeps its settings"
ok "starts with the server, without an adapter, and keeps its settings"
in_vm "curl -fsS -c /root/c -H 'X-SongLight: 1' -d '{\"do\":\"open\",\"pin\":\"2468\"}' $address/do" > /dev/null
plug; sending "and uses one plugged in after that"
in_vm "pct exec $id -- /usr/local/bin/songlight-box reset-pin"; sleep 2
state | grep -q '"new":true' || bad "reset-pin removes the PIN"; ok "reset-pin removes the PIN"
in_vm poweroff || true
