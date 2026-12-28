#!/bin/bash
# sysdeck-selinuxd on a machine that SELinux rules (M21 and M13 of docs/design/security-audit.md):
# it does nothing until root gives it its files, and then it switches the mode and a boolean with no
# capability at all, in its own domain, with nothing refused.
. /home/tester/lib.sh

phase install
install_sysdeck
if [ "$DIST" != rpm ]; then
    echo "SKIP: this check is for a machine with SELinux"
    summary
    exit
fi

call() { busctl call org.sysdeck.Selinux1 /org/sysdeck/Selinux1 org.sysdeck.Selinux1 "$@" 2>&1 | head -1; }
boolean=httpd_can_network_connect
value() { getsebool "$boolean" | awk '{print $3}'; }

phase "before root gives it its files"
out=$(call SetMode bbb false true false)
note "$out"
check "the mode is not switched" test "$(getenforce)" = Enforcing
says "the service says that it was not given its files, and how to give them" "$out" "sysdeck-grant enable selinuxd"

phase "with its grant"
note "$(sysdeck-grant enable selinuxd 2>&1 | head -1)"
systemctl restart sysdeck-selinuxd
pid=$(systemctl show -p MainPID --value sysdeck-selinuxd)
label=$(label_of sysdeck-selinuxd)
if is_confined "$label"; then ok "it runs in its domain: $label"; else bad "it is not confined: $label"; fi
caps=$(grep -E '^Cap(Eff|Bnd|Amb)' "/proc/$pid/status" | awk '{print $2}' | sort -u | tr '\n' ' ')
check "it holds no capability ($caps)" test "$caps" = "0000000000000000 "
forget_denials

out=$(call SetMode bbb false true false)
check "it switches to permissive ($out)" test "$(getenforce)" = Permissive
out=$(call SetMode bbb true false false)
check "and back to enforcing ($out)" test "$(getenforce)" = Enforcing
setenforce 1
check "the boolean is off to begin with" test "$(value)" = off
out=$(call SetBoolean sbbb "$boolean" true false false)
check "it turns a boolean on ($out)" test "$(value)" = on
out=$(call SetBoolean sbbb "$boolean" false true false)
check "and off again ($out)" test "$(value)" = off
out=$(call SetBoolean sbbb "$boolean" true true false)
check "a boolean that is not as the caller saw it is left alone" test "$(value)" = off
out=$(call SetBoolean sbbb not_a_boolean_of_selinux true false false)
says "what is not a boolean is refused" "$out" "Call failed"
nothing_was_denied "while it switched the mode and the boolean"

summary
