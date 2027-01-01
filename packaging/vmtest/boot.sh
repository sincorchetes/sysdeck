#!/bin/sh
# Runs inside the container of the Dockerfile. Boots the cloud image of one distribution with KVM,
# copies the packages in, runs one check in it as root over ssh, writes what it printed to /out and
# powers the machine off. The disk is an overlay of the image, so the image is never changed, and
# the machine is thrown away with the container.
#
#   boot.sh NAME IMAGE CHECK
#
# NAME names the log (/out/NAME.log, and NAME.console.log for the serial console), IMAGE is a file
# of /images, CHECK a file of /checks. The packages are whatever is in /packages. It ends with the
# status of the check; 2 if the machine never answered.
set -u
name=$1
image=$2
check=$3

work=/work/$name
rm -rf "$work"
mkdir -p "$work"
cd "$work" || exit 2

# A key and a user for this run only: cloud-init makes the user and lets it be root.
ssh-keygen -q -t ed25519 -N '' -f key
cat >user-data <<EOF
#cloud-config
users:
  - name: tester
    sudo: ALL=(ALL) NOPASSWD:ALL
    shell: /bin/bash
    ssh_authorized_keys:
      - $(cat key.pub)
EOF
printf 'instance-id: %s-1\nlocal-hostname: %s\n' "$name" "$name" >meta-data
genisoimage -quiet -output seed.iso -volid cidata -joliet -rock user-data meta-data
qemu-img create -q -f qcow2 -F qcow2 -b "/images/$image" overlay.qcow2 20G

qemu-system-x86_64 -enable-kvm -cpu host -m "${VMTEST_MEMORY:-4096}" -smp "${VMTEST_CPUS:-4}" \
    -display none -vga virtio -serial "file:$work/console.log" -daemonize -pidfile "$work/pid" \
    -drive file=overlay.qcow2,if=virtio \
    -drive file=seed.iso,media=cdrom,readonly=on \
    -netdev user,id=n0,hostfwd=tcp:127.0.0.1:2222-:22 \
    -device virtio-net-pci,netdev=n0

options="-i $work/key -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5 -o LogLevel=ERROR"
stop() {
    cp "$work/console.log" "/out/$name.console.log" 2>/dev/null
    # shellcheck disable=SC2086
    ssh -p 2222 $options tester@127.0.0.1 'sudo poweroff' 2>/dev/null
    sleep 5
    # QEMU takes its pid file away when it ends by itself.
    if [ -f "$work/pid" ]; then kill "$(cat "$work/pid")" 2>/dev/null; fi
}

up=no
tries=0
while [ "$tries" -lt 120 ]; do
    # shellcheck disable=SC2086
    if ssh -p 2222 $options tester@127.0.0.1 true 2>/dev/null; then
        up=yes
        break
    fi
    tries=$((tries + 1))
    sleep 5
done
if [ "$up" != yes ]; then
    {
        echo "FAIL: the machine did not answer ssh in 10 minutes"
        tail -30 "$work/console.log"
    } >"/out/$name.log"
    stop
    exit 2
fi

# shellcheck disable=SC2086
scp -P 2222 $options /packages/* /checks/lib.sh /checks/type.py "/checks/$check" tester@127.0.0.1:/home/tester/ >/dev/null
# shellcheck disable=SC2086
ssh -n -p 2222 -o ServerAliveInterval=10 -o ServerAliveCountMax=6 $options tester@127.0.0.1 \
    "sudo timeout ${VMTEST_TIMEOUT:-900} bash /home/tester/$check" >"/out/$name.log" 2>&1
status=$?
echo "exit status of the check: $status" >>"/out/$name.log"
stop
exit "$status"
