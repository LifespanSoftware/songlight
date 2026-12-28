#!/bin/bash
# Two pretend Wi-Fi radios: the box has one, and the other plays a phone, then a router.
set -euo pipefail
cd "$(dirname "$0")/../.."
. box/test/vm.sh
start_vm songlight
in_vm bash -s > "$work/apt.log" 2>&1 << 'END' || { tail -30 "$work/apt.log"; exit 1; }
set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -yq network-manager dnsmasq-base polkitd iw rfkill hostapd wpasupplicant isc-dhcp-client dnsmasq curl avahi-daemon
systemctl disable --now dnsmasq hostapd || true
# The virtual cable is only for this test, so the box is told to look past it.
echo -e '[keyfile]\nunmanaged-devices=type:ethernet;interface-name:wlan1' > /etc/NetworkManager/conf.d/test.conf
modprobe mac80211_hwsim radios=2
systemctl restart NetworkManager
END
to_vm box /root/box
in_vm 'rfkill block wifi; bash /root/box/wifi.sh && SONGLIGHT_FROM=file:///root/box/out bash /root/box/install.sh' | tail -2
bad() { echo "FAIL  $1"; in_vm "journalctl -u songlight-box -u NetworkManager -n 60 --no-pager; nmcli device; nmcli con; iw dev; cat /tmp/*.log" || true; exit 1; }
in_vm 'cat > /root/phone.conf' << 'END'
network={
  ssid="SongLight"
  psk="songlight"
}
END
in_vm 'cat > /root/router.conf' << 'END'
interface=wlan1
ssid=Home: up
channel=1
hw_mode=g
wpa=2
wpa_key_mgmt=WPA-PSK
rsn_pairwise=CCMP
wpa_passphrase=correct horse
END
router_on() { in_vm 'ip netns exec other ip addr flush dev wlan1; ip netns exec other ip addr add 192.168.77.1/24 dev wlan1
  ip netns exec other hostapd -B /root/router.conf > /tmp/hostapd.log
  ip netns exec other dnsmasq --conf-file=/dev/null --port=0 --interface=wlan1 --dhcp-range=192.168.77.10,192.168.77.50 --pid-file=/tmp/dhcp.pid --log-facility=/tmp/dnsmasq.log'; }
router_off() { in_vm 'pkill hostapd; kill $(cat /tmp/dhcp.pid); sleep 1' || true; }
phone_on() { in_vm 'ip netns exec other wpa_supplicant -B -i wlan1 -c /root/phone.conf -f /tmp/wpa.log > /dev/null; ip netns exec other timeout 40 dhclient -1 -sf /bin/true -lf /tmp/lease -pf /tmp/dhclient.pid wlan1; a=$(awk "/fixed-address/ { print \$2 }" /tmp/lease | tail -1 | tr -d ";"); ip netns exec other ip addr add $a/24 dev wlan1; echo "phone has $a"'; }
phone_off() { in_vm 'pkill wpa_supplicant -f phone.conf; kill $(cat /tmp/dhclient.pid) 2> /dev/null; ip netns exec other ip addr flush dev wlan1; rm -f /tmp/lease' || true; }
# The second radio lives apart, like another machine.
in_vm 'ip netns add other; iw phy "phy$(iw dev wlan1 info | awk "/wiphy/ { print \$2 }")" set netns name other; ip netns exec other ip link set lo up; ip netns exec other ip link set wlan1 up'
router_on
in_vm 'systemctl restart songlight-box'
own() { in_vm 'nmcli -t -f NAME connection show --active' | grep -qx songlight-own; }
for _ in $(seq 45); do own && break; sleep 2; done
own || bad "makes its own Wi-Fi when there is no other"; ok "makes its own Wi-Fi when there is no other"
router_off
phone_on
other() { in_vm "ip netns exec other $*"; }
other 'curl -fsS -m 10 -D - http://10.42.0.1/generate_204 -H "Host: connectivitycheck.gstatic.com"' | grep -q 'Location: http://10.42.0.1/' || bad "a phone that joins it is shown the setup page"
in_vm 'ip netns exec other busybox nslookup connectivitycheck.gstatic.com 10.42.0.1 2>&1 || ip netns exec other python3 -c "
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.settimeout(5)
s.sendto(bytes.fromhex(\"123401000001000000000000\") + b\"\x04test\x07example\x00\x00\x01\x00\x01\", (\"10.42.0.1\", 53))
r = s.recv(512); print(socket.inet_ntoa(r[-4:]))"' | grep -q 10.42.0.1 || bad "every name leads to the box"
ok "a phone that joins it is shown the setup page"
press() { other "curl -fsS -m 10 -b /tmp/c -c /tmp/c -H 'X-SongLight: 1' -d '$1' http://$2/do" > /dev/null; }
press '{"do":"open","pin":"2468"}' 10.42.0.1
other 'curl -fsS -b /tmp/c http://10.42.0.1/state' | grep -q '"name":"Home: up"' || bad "lists the home Wi-Fi"; ok "lists the home Wi-Fi"
swap_and_join() { press "{\"do\":\"join\",\"name\":\"Home: up\",\"password\":\"$1\"}" 10.42.0.1; phone_off; router_on; }
swap_and_join 'wrong horse'
sleep 20
for _ in $(seq 40); do own && break; sleep 2; done
own || bad "comes back after a wrong password"
router_off; phone_on
for _ in $(seq 20); do other 'curl -fsS -m 3 -b /tmp/c http://10.42.0.1/state' | grep -q "password didn" && break; sleep 2; done
other 'curl -fsS -b /tmp/c http://10.42.0.1/state' | grep -q "password didn" || bad "comes back after a wrong password, and says so"; ok "comes back after a wrong password, and says so"
swap_and_join 'correct horse'
home() { in_vm 'nmcli -t -f NAME connection show --active' | grep -qx songlight-home; }
for _ in $(seq 40); do home && break; sleep 2; done
home || bad "joins with the right one"; ok "joins with the right one"
sleep 4
box=$(in_vm "ip -4 -o addr show wlan0 | grep -oE '192.168.77.[0-9]+' | head -1")
other "curl -fsS -m 5 -b /tmp/c http://$box/state" | grep -q '"joined":"Home: up"' || bad "and is there on the home network"; ok "and is there on the home network"
router_off
in_vm 'reboot' || true
sleep 12; wait_for_vm
in_vm 'modprobe mac80211_hwsim radios=2; sleep 2; ip netns add other; iw phy "phy$(iw dev wlan1 info | awk "/wiphy/ { print \$2 }")" set netns name other; ip netns exec other ip link set lo up; ip netns exec other ip link set wlan1 up; systemctl restart NetworkManager songlight-box'
for _ in $(seq 45); do own && break; sleep 2; done
own || bad "makes its own again if the router is off"; ok "makes its own again if the router is off"
router_on
for _ in $(seq 130); do home && break; sleep 2; done
home || bad "goes home by itself when the router is back"; ok "goes home by itself when the router is back"
in_vm poweroff || true
