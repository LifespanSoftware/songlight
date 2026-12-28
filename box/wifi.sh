#!/bin/bash
# Lets SongLight Box look after the Wi-Fi, as it does on a Raspberry Pi. Needs
# NetworkManager with dnsmasq. ROOT is the mounted image, or empty for this computer.
set -euo pipefail
ROOT="${ROOT:-}"

# SongLight looks after the Wi-Fi itself.
echo 'OPTIONS="--wifi"' > "$ROOT/etc/default/songlight-box"
install -m 600 /dev/stdin "$ROOT/etc/NetworkManager/system-connections/songlight-own.nmconnection" << 'END'
[connection]
id=songlight-own
uuid=5f0c2c0e-5b0e-4c5a-9a0b-6d5f6e676c74
type=wifi
autoconnect=false

[wifi]
mode=ap
ssid=SongLight
band=bg
channel=6

[wifi-security]
key-mgmt=wpa-psk
psk=songlight
proto=rsn;
pairwise=ccmp;
group=ccmp;
pmf=1

[ipv4]
method=shared
address1=10.42.0.1/24

[ipv6]
method=disabled
END
# Phones that join it are shown the setup page.
echo 'address=/#/10.42.0.1' > "$ROOT/etc/NetworkManager/dnsmasq-shared.d/songlight.conf"
cat > "$ROOT/etc/polkit-1/rules.d/50-songlight.rules" << 'END'
polkit.addRule(function (action, subject) {
  if (subject.user == "songlight" && action.id.indexOf("org.freedesktop.NetworkManager.") == 0) return polkit.Result.YES;
});
END

[ -n "$ROOT" ] || nmcli connection reload
