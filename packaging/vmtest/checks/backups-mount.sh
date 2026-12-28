#!/bin/bash
# What the profiles of AppArmor of the classes of the backups that mount LVM and Btrfs let them mount
# (L1 of docs/design/security-audit.md): what each class asks, and nothing else. `mount` must ask
# with mount(2) for AppArmor to see the options, which is why the classes set
# LIBMOUNT_FORCE_MOUNT2=always: without it the same mount is refused.
. /home/tester/lib.sh

phase install
install_sysdeck lvm2 e2fsprogs xfsprogs btrfs-progs
if [ "$DIST" != deb ]; then
    echo "SKIP: this check is for a machine with AppArmor"
    summary
    exit
fi

profile=sysdeck-backup-run
rules=$(grep -c '^  mount ' "/etc/apparmor.d/$profile")
check "the profile has one rule of mount ($rules)" test "$rules" = 1

truncate -s 1400M /tmp/pv.img
loop=$(losetup --show -f /tmp/pv.img)
vgcreate -q vg0 "$loop" >/dev/null 2>&1
lvcreate -q -y -n e -L 100M vg0 >/dev/null 2>&1 && mkfs.ext4 -q /dev/vg0/e
lvcreate -q -y -n x -L 400M vg0 >/dev/null 2>&1 && mkfs.xfs -q /dev/vg0/x
lvcreate -q -y -n b -L 400M vg0 >/dev/null 2>&1 && mkfs.btrfs -q /dev/vg0/b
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

phase "LVM: what the class asks"
check "ext4, as the class asks, is mounted" mounts mount2 /dev/vg0/e -t ext4 -o ro,noload,nosuid,nodev,noexec
check "XFS, as the class asks, is mounted" mounts mount2 /dev/vg0/x -t xfs -o ro,nouuid,norecovery,nosuid,nodev,noexec

phase "LVM: what it must not"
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

profile=sysdeck-backup-run-btrfs
rules=$(grep -c '^  mount ' "/etc/apparmor.d/$profile")
check "the profile of Btrfs has two rules of mount ($rules)" test "$rules" = 2

phase "Btrfs: what the class asks"
check "the top level is mounted, so that the snapshots can be made in it" mounts mount2 /dev/vg0/b -t btrfs -o subvolid=5,nosuid,nodev,noexec
check "a snapshot is mounted, read only" mounts mount2 /dev/vg0/b -t btrfs -o ro,nosuid,nodev,noexec,subvolid=5

phase "Btrfs: what it must not"
refused "with exec left it is refused" mounts mount2 /dev/vg0/b -t btrfs -o subvolid=5,nosuid,nodev
refused "with no options it is refused" mounts mount2 /dev/vg0/b -t btrfs
refused "what is not Btrfs is refused" mounts mount2 /dev/vg0/e -t ext4 -o ro,nosuid,nodev,noexec
refused "nothing is mounted outside the folder of the mounts" env LIBMOUNT_FORCE_MOUNT2=always aa-exec -p "$profile" -- /usr/bin/mount -t btrfs -o ro,nosuid,nodev,noexec /dev/vg0/b /mnt/elsewhere
how=$(mounts new /dev/vg0/b -t btrfs -o subvolid=5,nosuid,nodev,noexec)
check "with the newer calls of mount the mount of the class is refused (${how:-refused})" test -z "$how"

summary
