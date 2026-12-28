#!/bin/bash
# The service of ZFS, its six classes and the two classes of ZFS of the backups, with a real ZFS and
# the policy as the package leaves it (M11 of docs/design/security-audit.md): every kind of request
# is done, and the policy refuses nothing that they need.
. /home/tester/lib.sh

phase install
if [ "$DIST" = rpm ]; then
    dnf -y install epel-release >/dev/null 2>&1
    dnf -y install "https://zfsonlinux.org/epel/zfs-release-3-0$(rpm --eval '%{dist}').noarch.rpm" >/dev/null 2>&1
    dnf config-manager --disable zfs >/dev/null 2>&1
    dnf config-manager --enable zfs-kmod >/dev/null 2>&1
    install_sysdeck zfs socat
else
    sed -i 's/^Components: main$/Components: main contrib/' /etc/apt/sources.list.d/*.sources
    apt-get update -qq >/dev/null 2>&1
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "linux-headers-$(uname -r)" >/tmp/headers.out 2>&1 || tail -3 /tmp/headers.out
    install_sysdeck zfs-dkms zfsutils-linux socat
    # TEST ONLY: the disks here are files (loop devices), which the profile does not name; a real
    # pool is on sd, vd, nvme, md or mmcblk. It is the file that the administrator would write.
    mkdir -p /etc/apparmor.d/local
    printf '/dev/loop* rw,\n' >/etc/apparmor.d/local/sysdeck-zfs-run
    apparmor_parser -r /etc/apparmor.d/sysdeck-zfs-run
fi
modprobe zfs
check "ZFS is loaded ($(cat /sys/module/zfs/version 2>/dev/null))" test -e /dev/zfs
systemctl restart sysdeck-zfsd

call() { busctl call org.sysdeck.Zfs1 /org/sysdeck/Zfs1 org.sysdeck.Zfs1 Run asb "$#" "$@" false 2>&1 | cut -c1-160; }
# with_secret PASSPHRASE WORDS...: the passphrase goes in a pipe, never in the message.
with_secret() {
    pass=$1
    shift
    busctl call org.sysdeck.Zfs1 /org/sysdeck/Zfs1 org.sysdeck.Zfs1 RunWithSecret ashb "$#" "$@" 3 false \
        3< <(printf '%s' "$pass") 2>&1 | cut -c1-160
}
guid() { zfs get -H -o value guid "$1" 2>/dev/null; }
prop() { zfs get -H -o value "$1" "$2" 2>/dev/null; }

phase "the service on the bus"
truncate -s 300M /tmp/d1.img /tmp/d2.img /tmp/d3.img
l1=$(losetup --show -f /tmp/d1.img)
l2=$(losetup --show -f /tmp/d2.img)
l3=$(losetup --show -f /tmp/d3.img)
forget_denials
says "the list is read (class read)" "$(call list)" "as "
label=$(label_of sysdeck-zfsd)
if is_confined "$label"; then ok "sysdeck-zfsd is confined: $label"; else bad "sysdeck-zfsd is not confined: $label"; fi
note "$(call create-pool tank mirror "$l1" "$l2")"
check "a mirrored pool is made (class create)" zpool list -H tank
note "$(call create-dataset tank/data)"
check "a dataset is made (class dataset)" zfs list -H tank/data
note "$(call set tank/data "$(guid tank/data)" compression lz4)"
check "a property is set" test "$(prop compression tank/data)" = lz4
note "$(call snapshot tank/data "$(guid tank/data)" before)"
check "a snapshot is made" zfs list -H -t snapshot tank/data@before
note "$(call scrub tank "$(zpool get -H -o value guid tank)")"
check "a scrub is started (class pool)" sh -c "zpool status tank | grep -q scrub"
note "$(with_secret "a passphrase of the check" create-encrypted tank/enc)"
check "an encrypted dataset is made, its passphrase in a pipe (class key)" test "$(prop keystatus tank/enc)" = available
zfs unmount tank/enc 2>/dev/null
note "$(call unload-key tank/enc "$(guid tank/enc)")"
check "its key is unloaded" test "$(prop keystatus tank/enc)" = unavailable
note "$(with_secret "a passphrase of the check" load-key tank/enc "$(guid tank/enc)")"
check "and loaded again" test "$(prop keystatus tank/enc)" = available
note "$(call destroy-snapshot tank/data@before "$(guid tank/data@before)")"
refused "a snapshot is destroyed (class destroy)" zfs list -H -t snapshot tank/data@before
note "$(call destroy-dataset tank/enc "$(guid tank/enc)")"
refused "a dataset is destroyed" zfs list -H tank/enc
note "$(call create-pool extra stripe "$l3")"
check "a second pool is made" zpool list -H extra
note "$(call export extra "$(zpool get -H -o value guid extra)")"
refused "and exported" zpool list -H extra
note "$(call destroy-dataset tank/data 1)"
check "a dataset named with a wrong guid is left alone" zfs list -H tank/data

phase "the two classes of the backups"
mkdir -p /etc/sysdeck /run/sysdeck-backup-mnt
printf 'zfs:tank/data /tank/data\n' >/etc/sysdeck/backup-volumes
systemctl start sysdeck-backup-run-zfs-snapshot.socket sysdeck-backup-run-zfs-mount.socket
ask() { printf '%s\n' "$2" | socat -t 20 - "UNIX-CONNECT:/run/sysdeck-backup-zfs-$1.sock" 2>&1 | head -3 | tr '\n' ' '; }
name=sysdeck-bak-20270115T080000Z-00000000000000ab
snap=tank/data@$name
at=/run/sysdeck-backup-mnt/00ab
says "a dataset on the list is inspected" "$(ask snapshot "zinspect dataset=tank/data")" "OK filesystem=1"
note "$(ask snapshot "zcreate dataset=tank/data name=$name")"
check "a snapshot is made" zfs list -H -t snapshot "$snap"
ref="dataset=tank/data name=$name guid=$(guid "$snap")"
note "$(ask snapshot "zhold $ref")"
check "it is held" sh -c "zfs holds -H $snap | grep -q ."
says "it is listed as ours" "$(ask snapshot "zours dataset=tank/data")" "OK count=1"
note "$(ask mount "zmount $ref at=$at")"
check "it is mounted in the folder of the mounts" findmnt -n "$at"
says "read only, and nothing in it can be run" "$(findmnt -n -o OPTIONS "$at")" "ro,nosuid,nodev,noexec"
note "$(ask mount "zunmount at=$at")"
refused "it is unmounted" findmnt -n "$at"
note "$(ask snapshot "zrelease $ref")"
refused "it is released" sh -c "zfs holds -H $snap | grep -q ."
note "$(ask snapshot "zdestroy $ref")"
refused "it is destroyed" zfs list -H -t snapshot "$snap"
nothing_was_denied "while ZFS was asked for all of that"

if [ "$DIST" = deb ]; then
    phase "what the profiles refuse"
    mkdir -p /mnt/elsewhere /run/sysdeck-backup-mnt/00cd
    refused "the class of the service does not read /etc/shadow" aa-exec -p sysdeck-zfs-run -- /usr/sbin/zfs get -H all /etc/shadow
    refused "nor runs a program that is not its own" aa-exec -p sysdeck-zfs-run -- /bin/sh -c /usr/bin/id
    refused "nor does the class of the backups" aa-exec -p sysdeck-backup-run-zfs -- /bin/sh -c /usr/bin/id
    refused "ZFS is not mounted outside the folder of the mounts" aa-exec -p sysdeck-backup-run-zfs -- /usr/bin/mount -t zfs -o ro,nosuid,nodev,noexec tank/data /mnt/elsewhere
    refused "nor so that it can be written, inside it" aa-exec -p sysdeck-backup-run-zfs -- /usr/bin/mount -t zfs tank/data /run/sysdeck-backup-mnt/00cd
fi

summary
