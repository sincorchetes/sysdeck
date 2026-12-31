#!/bin/bash
# The unit that freezes libvirt guests, with libvirt as the distribution ships it (H4 of
# docs/design/security-audit.md): the package gives its user nothing over libvirt, and the unit
# serves nothing while libvirt does not ask polkit about each call. Once the two steps of
# packaging/README.md are done by hand, it serves, and its user still cannot define a machine.
. /home/tester/lib.sh

phase install
if [ "$DIST" = rpm ]; then
    install_sysdeck libvirt-daemon-driver-qemu libvirt-daemon-config-network libvirt-daemon-proxy libvirt-client qemu-kvm-core socat
else
    install_sysdeck libvirt-daemon-system libvirt-clients socat
fi
note "$(virsh --version 2>&1 | head -1) on $(ls /etc/libvirt/*.conf | grep -E 'libvirtd|virtqemud' | tr '\n' ' ')"
for daemon in libvirtd virtqemud; do systemctl start "$daemon" >/dev/null 2>&1; done

domain=/tmp/vmtest-domain.xml
cat >"$domain" <<'EOF'
<domain type='qemu'><name>vmtest</name><memory>65536</memory><os><type>hvm</type></os></domain>
EOF
chmod 0644 "$domain"
as_guest() { runuser -u sysdeck-backup-guest -- env HOME=/tmp "$@" 2>&1; }
# Asks the unit once, as the user of the runs (the owner of its socket), with an empty request.
ask_unit() { runuser -u sysdeck-backup -- socat -u /dev/null UNIX-CONNECT:/run/sysdeck-backup-guest.sock 2>&1; sleep 2; }
unit_said() { journalctl -q -u 'sysdeck-backup-guest-run@*' --since "$1" --no-pager -o cat 2>/dev/null; }

[ "$DIST" = rpm ] && semanage permissive -a sysdeck_backup_guest_t && note "MEASURING: the domain is permissive"
forget_denials
phase "as the package leaves it"
refused "no rule of polkit installed names the user of the unit (but in a comment)" sh -c \
    "grep -rhs sysdeck-backup-guest /etc/polkit-1/rules.d /usr/share/polkit-1/rules.d | grep -qv '^ *//'"
check "the example of the rule is with the documentation" test -f /usr/share/doc/sysdeck/polkit-backup-guest.rules.example
out=$(as_guest virsh -c qemu:///system define "$domain")
note "$out"
refused "its user cannot define a machine" sh -c "virsh -c qemu:///system list --all --name | grep -qx vmtest"
says "libvirt refused it" "$out" "error"
systemctl start sysdeck-backup-guest-run.socket
check "the socket of the unit listens" test -S /run/sysdeck-backup-guest.sock
since=$(date '+%Y-%m-%d %H:%M:%S')
ask_unit
said=$(unit_said "$since")
note "$(printf '%s\n' "$said" | head -3)"
says "the unit served nothing and said why" "$said" 'libvirt is not told to ask polkit'

phase "libvirt told to ask polkit, and the rule copied"
for file in /etc/libvirt/libvirtd.conf /etc/libvirt/virtqemud.conf; do
    [ -f "$file" ] && echo 'access_drivers = [ "polkit" ]' >>"$file"
done
for daemon in libvirtd virtqemud; do systemctl try-restart "$daemon" >/dev/null 2>&1; done
# Where the daemons are the split ones, the sockets of libvirt itself are those of its proxy.
if [ -f /etc/libvirt/virtqemud.conf ]; then
    systemctl enable --now virtproxyd.socket virtproxyd-ro.socket 2>&1 | grep -iv created | sed 's/^/   /'
fi
note "the sockets of libvirt: $(ls /run/libvirt | grep '^libvirt-sock' | tr '\n' ' ')"
cp /usr/share/doc/sysdeck/polkit-backup-guest.rules.example /etc/polkit-1/rules.d/61-sysdeck-backup-guest.rules
sleep 2
out=$(as_guest virsh -c qemu:///system list --all --name)
note "list: $(printf '%s' "$out" | head -2 | tr '\n' ' ')"
out=$(as_guest virsh -c qemu:///system define "$domain")
note "define: $out"
refused "its user still cannot define a machine" sh -c "virsh -c qemu:///system list --all --name | grep -qx vmtest"
says "libvirt asked polkit and refused it" "$out" "denied"
since=$(date '+%Y-%m-%d %H:%M:%S')
ask_unit
said=$(unit_said "$since")
note "$(printf '%s\n' "$said" | head -3)"
case "$said" in
"") bad "the unit said nothing: it may not have run" ;;
*"libvirt is not told"*) bad "the unit still refuses to serve" ;;
*) ok "the unit takes the request now (and turns down an empty one)" ;;
esac

phase "the program reads a machine, confined, over the connection that polkit judges"
virsh -c qemu:///system define "$domain" >/dev/null 2>&1
uuid=$(virsh -c qemu:///system domuuid vmtest 2>/dev/null | head -1)
program=$(grep -m1 '^ExecStart=' /usr/lib/systemd/system/sysdeck-backup-guest-run@.service | sed 's/^ExecStart=//; s/ .*//')
out=$(systemd-run --quiet --wait --pipe -p User=sysdeck-backup-guest "$program" pin "$uuid" 2>&1)
note "pin of $uuid: $out"
if printf '%s' "$out" | grep -qE '^[0-9a-f]{64}$'; then
    ok "it reads the disks of the machine"
else
    bad "it cannot read the machine"
fi
virsh -c qemu:///system undefine vmtest >/dev/null 2>&1

nothing_was_denied "libvirt and the unit"
summary
