#!/bin/bash
# Installs SongLight Box on Raspberry Pi OS, Debian or Ubuntu, or updates it. Run as root:
#   curl -fsSL https://github.com/LifespanSoftware/songlight/releases/latest/download/songlight-box-install.sh | sudo bash
# With ROOT set it installs into a mounted disk image instead of this computer.
set -euo pipefail

main() {
  local home=https://github.com/LifespanSoftware/songlight/releases
  local from="${SONGLIGHT_FROM:-$home/${1:+download/}${1:-latest/download}}"
  local root="${ROOT:-}" lib=/usr/local/lib/songlight-box bin=/usr/local/bin/songlight-box
  fail() { echo "SongLight Box was not installed: $*" >&2; exit 1; }

  [ "$(id -u)" = 0 ] || fail "run this with sudo."
  command -v systemctl > /dev/null || fail "this needs a system with systemd, such as Debian."
  local kind="${ARCH:-$(uname -m)}"
  case "$kind" in
    x86_64 | aarch64) ;;
    armv*) fail "this Pi is running 32-bit software. Use the 64-bit Raspberry Pi OS, on a Pi 3 or later or a Zero 2 W." ;;
    *) fail "there is no version for $kind." ;;
  esac

  # Fetch it, and check it arrived whole.
  local tmp file="songlight-box-$kind"
  tmp=$(mktemp -d)
  # shellcheck disable=SC2064
  trap "rm -rf '$tmp'" EXIT
  if [ -z "$root" ]; then
    local missing=()
    command -v curl > /dev/null || missing+=(curl ca-certificates)
    [ -e /usr/sbin/avahi-daemon ] || missing+=(avahi-daemon)
    if [ ${#missing[@]} -gt 0 ]; then
      echo "Installing ${missing[*]}"
      { apt-get update -q && DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends "${missing[@]}"; } > "$tmp/apt.log" 2>&1 ||
        { tail -5 "$tmp/apt.log" >&2; fail "it could not install ${missing[*]}."; }
    fi
  fi
  curl -fsSL --retry 3 -o "$tmp/$file" "$from/$file" || fail "it could not be downloaded."
  curl -fsSL --retry 3 -o "$tmp/sums" "$from/SHA256SUMS.txt" || fail "its checksums could not be downloaded."
  (cd "$tmp" && tr -d '\r' < sums | awk -v f="$file" '$2 == f' > one && [ -s one ] && sha256sum -c --quiet one) || fail "the download was damaged. Try again."
  chmod 755 "$tmp/$file"

  mkdir -p "$root$lib" "$root/usr/local/bin" "$root/etc/sysusers.d" "$root/etc/systemd/system" "$root/etc/default"
  if [ ! -e "$root/etc/default/songlight-box" ]; then
    local options=""
    # Something else, such as a website, may already be here.
    if [ -z "$root" ] && command -v ss > /dev/null && ss -Hltn 'sport = :80' | grep -q .; then options="--port 8080"; fi
    echo "OPTIONS=\"$options\"" > "$root/etc/default/songlight-box"
  fi

  cat > "$root/etc/sysusers.d/songlight.conf" << 'END'
g dialout 20
u songlight - "SongLight Box" /var/lib/SongLight
m songlight dialout
END

  cat > "$root$lib/prepare" << 'END'
#!/bin/sh
# Runs as root just before SongLight Box starts.
# A Proxmox container is given its USB adapters here.
for d in /dev/songlight/tty*; do
  [ -e "$d" ] && [ ! -e "/dev/${d##*/}" ] && ln -s "$d" "/dev/${d##*/}"
done
# Raspberry Pi OS keeps Wi-Fi off until told otherwise.
[ -x /usr/sbin/rfkill ] && /usr/sbin/rfkill unblock wifi
# Forgot the PIN? Put an empty file called reset-pin on the memory card.
if [ -e /boot/firmware/reset-pin ] || [ -e /boot/firmware/reset-pin.txt ]; then
  touch /var/lib/SongLight/reset-pin && rm -f /boot/firmware/reset-pin /boot/firmware/reset-pin.txt
fi
exit 0
END

  cat > "$root$lib/update" << 'END'
#!/bin/bash
# Installs the newest SongLight Box, if there is one. Runs every night.
set -euo pipefail
home=https://github.com/LifespanSoftware/songlight/releases
page=$(curl -fsSLI --retry 3 -o /dev/null -w '%{url_effective}' "$home/latest")
new="${page##*/v}" old=$(/usr/local/bin/songlight-box version)
[[ "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Could not tell which version is newest"; exit 1; }
[ "$new" != "$old" ] && [ "$(printf '%s\n%s\n' "$new" "$old" | sort -V | tail -1)" = "$new" ] || exit 0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
curl -fsSL --retry 3 -O "$home/download/v$new/SHA256SUMS.txt"
curl -fsSL --retry 3 -O "$home/download/v$new/songlight-box-install.sh"
tr -d '\r' < SHA256SUMS.txt | grep ' songlight-box-install.sh$' | sha256sum -c --quiet
bash songlight-box-install.sh "v$new"
END
  chmod 755 "$root$lib/prepare" "$root$lib/update"

  cat > "$root/etc/systemd/system/songlight-box.service" << 'END'
[Unit]
Description=SongLight Box, DMX lights that follow the music
After=network.target NetworkManager.service

[Service]
User=songlight
SupplementaryGroups=dialout
Environment=APPDATA=/var/lib
StateDirectory=SongLight
StateDirectoryMode=0700
EnvironmentFile=/etc/default/songlight-box
ExecStartPre=+/usr/local/lib/songlight-box/prepare
ExecStart=/usr/local/bin/songlight-box $OPTIONS
Restart=always
RestartSec=2
TimeoutStopSec=5
# Steady timing for the lights.
Nice=-10
# Only what it needs.
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX AF_NETLINK
MemoryMax=200M

[Install]
WantedBy=multi-user.target
END

  cat > "$root/etc/systemd/system/songlight-box-update.service" << 'END'
[Unit]
Description=Update SongLight Box

[Service]
Type=oneshot
ExecStart=/usr/local/lib/songlight-box/update
END

  cat > "$root/etc/systemd/system/songlight-box-update.timer" << 'END'
[Unit]
Description=Update SongLight Box every night

[Timer]
OnCalendar=*-*-* 05:00
RandomizedDelaySec=2h

[Install]
WantedBy=timers.target
END

  if [ -n "$root" ]; then
    mv "$tmp/$file" "$root$bin"
    systemctl --root="$root" enable --quiet songlight-box.service songlight-box-update.timer
    return
  fi

  systemd-sysusers songlight.conf
  local was=""
  if [ -e "$bin" ]; then was="$tmp/was"; cp -p "$bin" "$was"; fi
  # Moved into place in one go, so a power cut never leaves half of it.
  cp "$tmp/$file" "$bin.new" && sync "$bin.new" && mv "$bin.new" "$bin"
  systemctl daemon-reload
  systemctl enable --quiet songlight-box.service
  systemctl enable --quiet --now songlight-box-update.timer
  systemctl restart songlight-box.service || true
  sleep 4
  if ! systemctl is-active --quiet songlight-box.service || [ "$(systemctl show -p NRestarts --value songlight-box.service)" != 0 ]; then
    journalctl -u songlight-box.service -n 8 --no-pager >&2 || true
    if [ -n "$was" ]; then
      cp -p "$was" "$bin.new" && mv "$bin.new" "$bin"
      systemctl restart songlight-box.service
      fail "the new version would not start, so the old one was put back."
    fi
    fail "it would not start."
  fi

  local port ip
  port=$(sed -n 's/.*--port \([0-9]*\).*/:\1/p' /etc/default/songlight-box)
  ip=$(hostname -I | tr ' ' '\n' | grep -m1 -E '^[0-9.]+$' || hostname)
  echo "SongLight Box $("$bin" version) is running."
  echo "To set it up, open http://$ip$port in a browser on the same network."
}

main "$@"
