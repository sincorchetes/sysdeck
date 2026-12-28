#!/bin/bash
# What the profile of AppArmor of the class that mounts the snapshots of LVM lets it mount (L1 of
# docs/design/security-audit.md): what the class asks, read only, and nothing else. `mount` must ask
# with mount(2) for AppArmor to see the options, which is why the class sets
# LIBMOUNT_FORCE_MOUNT2=always: without it the same mount is refused.
. /home/tester/lib.sh

phase install
install_sysdeck lvm2 e2fsprogs xfsprogs
if [ "$DIST" != deb ]; then
    echo "SKIP: this check is for a machine with AppArmor"
    summary
    exit
fi

profile=sysdeck-backup-run
rules=$(grep -c '^  mount ' "/etc/apparmor.d/$profile")
check "the profile has one rule of mount ($rules)" test "$rules" = 1

truncate -s 900M /tmp/pv.img
loop=$(losetup --show -f /tmp/pv.img)
vgcreate -q vg0 "$loop" >/dev/null 2>&1
lvcreate -q -y -n e -L 100M vg0 >/dev/null 2>&1 && mkfs.ext4 -q /dev/vg0/e
lvcreate -q -y -n x -L 400M vg0 >/dev/null 2>&1 && mkfs.xfs -q /dev/vg0/x
at=/run/sysdeck-backup-mnt/probe/
mkdir -p "$at"

# mounts WAY DEVICE ARGUMENTS...: under the profile; WAY is `mount2` (as the class asks) or `new`.
# What is mounted is printed and taken away.
mounts() {
    way=$1
    device=$2
    shift 2
    if [ "$way" = mount2 ]; then
        LIBMOUNT_FORCE_MOUNT2=always aa-exec -p "$profile" -- /usr/bin/mount "$@" "$device" "$at" >/dev/null 2>&1
    else
        aa-exec -p "$profile" -- /usr/bin/mount "$@" "$device" "$at" >/dev/null 2>&1
    fi
    status=$?
    if [ $status = 0 ]; then
        findmnt -n -o OPTIONS "$at" | cut -d, -f1
        umount "$at"
    fi
    return $status
}

phase "what the class asks"
check "ext4, as the class asks, is mounted" mounts mount2 /dev/vg0/e -t ext4 -o ro,noload,nosuid,nodev,noexec
check "XFS, as the class asks, is mounted" mounts mount2 /dev/vg0/x -t xfs -o ro,nouuid,norecovery,nosuid,nodev,noexec

phase "what it must not"
refused "read only alone is refused" mounts mount2 /dev/vg0/e -t ext4 -o ro
refused "read only with exec left is refused" mounts mount2 /dev/vg0/e -t ext4 -o ro,nosuid,nodev
how=$(mounts mount2 /dev/vg0/e -t ext4)
check "nothing is mounted so that it can be written (${how:-refused})" test "$how" != rw
how=$(mounts mount2 /dev/vg0/e -t ext4 -o rw,nosuid,nodev,noexec)
check "also when it is asked for by name (${how:-refused})" test "$how" != rw
mkdir -p /mnt/elsewhere
refused "nothing is mounted outside the folder of the mounts" env LIBMOUNT_FORCE_MOUNT2=always aa-exec -p "$profile" -- /usr/bin/mount -t ext4 -o ro,noload,nosuid,nodev,noexec /dev/vg0/e /mnt/elsewhere

phase "why the class sets the variable"
how=$(mounts new /dev/vg0/e -t ext4 -o ro,noload,nosuid,nodev,noexec)
check "with the newer calls of mount the same mount is refused (${how:-refused})" test -z "$how"

summary
