#!/bin/bash
# Every service of the system bus, as the package leaves it: it starts, it runs under its profile of
# AppArmor in enforce or in its domain of SELinux, the policy refuses nothing while it does, and it
# cannot write in /run if its unit is strict. And nothing was given at install (M13 of
# docs/design/security-audit.md).
. /home/tester/lib.sh

phase install
install_sysdeck

phase "nothing is given at install"
sysdeck-grant list 2>&1 | sed 's/^/   /'
refused "every grant is off" sh -c "sysdeck-grant list | grep -qw on"
refused "no rule of ours is in /etc/tmpfiles.d" sh -c "ls /etc/tmpfiles.d 2>/dev/null | grep -q sysdeck"

phase "/run in a strict unit"
writes_run() { # extra property, or nothing
    systemd-run --quiet --wait --pipe -p ProtectSystem=strict -p ProtectKernelTunables=yes \
        -p ProtectControlGroups=yes -p ProtectProc=invisible -p PrivateTmp=yes ${1:+-p "$1"} \
        sh -c 'touch /run/vmtest-probe 2>/dev/null && rm -f /run/vmtest-probe'
}
if writes_run ""; then note "a strict unit can write in /run on this systemd"; else note "a strict unit cannot write in /run on this systemd"; fi
if writes_run ReadOnlyPaths=/run; then bad "ReadOnlyPaths=/run does not close it"; else ok "ReadOnlyPaths=/run closes it"; fi
strict=$(grep -l '^ProtectSystem=strict' /usr/lib/systemd/system/sysdeck*.service | wc -l)
closed=$(grep -l '^ProtectSystem=strict' /usr/lib/systemd/system/sysdeck*.service | xargs grep -l '^ReadOnlyPaths=/run' | wc -l)
check "each of the $strict strict units of the package has it ($closed)" test "$strict" = "$closed"

phase "each service of the system bus"
forget_denials
for unit in /usr/lib/systemd/system/sysdeck*.service; do
    name=$(basename "$unit" .service)
    case "$name" in *@) continue ;; esac
    grep -q '^BusName=' "$unit" || continue
    systemctl start "$name" >/dev/null 2>&1
    if [ "$(systemctl show -p ConditionResult --value "$name")" = no ]; then
        # A service with no work on this machine (the one of SELinux where there is none).
        check "$name is not started: its condition is not met" test "$(systemctl is-active "$name")" = inactive
        continue
    fi
    check "$name starts" test "$(systemctl is-active "$name")" = active
    label=$(label_of "$name")
    if is_confined "$label"; then ok "$name is confined: $label"; else bad "$name is not confined: $label"; fi
    if grep -q '^ProtectSystem=strict' "$unit"; then
        pid=$(systemctl show -p MainPID --value "$name")
        refused "$name cannot write in /run" nsenter -t "$pid" -m sh -c 'touch /run/vmtest-probe 2>/dev/null && rm -f /run/vmtest-probe'
    fi
done
nothing_was_denied "while the services started"

summary
