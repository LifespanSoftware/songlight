# Shared by the tests that need a whole computer: starts Debian in a virtual machine.
work=$(mktemp -d)
ssh-keygen -q -t ed25519 -N '' -f "$work/key"
in_vm() { ssh -q -i "$work/key" -p 2222 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5 root@127.0.0.1 "$@"; }
to_vm() { scp -q -r -i "$work/key" -P 2222 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null "$1" "root@127.0.0.1:$2"; }
qemu() { echo "$1" | socat - "unix-connect:$work/monitor" > /dev/null; }
wait_for_vm() { for _ in $(seq 90); do in_vm true && return; sleep 2; done; echo "The virtual machine never answered"; tail -30 "$work/serial.log"; exit 1; }
ok() { echo "ok    $1"; }
start_vm() { # name, more qemu options
  curl -fsSL --retry 3 -o "$work/disk.qcow2" https://cloud.debian.org/images/cloud/trixie/latest/debian-13-generic-amd64.qcow2
  qemu-img resize -q "$work/disk.qcow2" 24G
  cat > "$work/user" << END
#cloud-config
hostname: $1
fqdn: $1.test
manage_etc_hosts: false
disable_root: false
ssh_authorized_keys: ["$(cat "$work/key.pub")"]
END
  cloud-localds "$work/seed.img" "$work/user"
  shift
  qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 8G -display none -serial "file:$work/serial.log" \
    -monitor "unix:$work/monitor,server,nowait" -drive "file=$work/disk.qcow2,if=virtio" -drive "file=$work/seed.img,if=virtio,format=raw" \
    -netdev user,id=n0,hostfwd=tcp:127.0.0.1:2222-:22 -device virtio-net-pci,netdev=n0,mac=52:54:00:00:00:01 "$@" &
  wait_for_vm
}
