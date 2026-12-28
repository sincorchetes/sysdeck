# Sourced by every check of packaging/vmtest: what they share. A check prints `PASS:` or `FAIL:` for
# each thing it looks at and ends with `summary`, whose status is the status of the check.
cd /home/tester || exit 1

fails=0
ok() { echo "PASS: $*"; }
bad() {
    echo "FAIL: $*"
    fails=$((fails + 1))
}
note() { echo "   $*"; }
phase() {
    echo
    echo "######## $1"
}
# check LABEL COMMAND...: passes if the command does.
check() {
    label=$1
    shift
    if "$@" >/dev/null 2>&1; then ok "$label"; else bad "$label"; fi
}
# refused LABEL COMMAND...: passes if the command fails.
refused() {
    label=$1
    shift
    if "$@" >/dev/null 2>&1; then bad "$label"; else ok "$label"; fi
}
# says LABEL TEXT WORDS: passes if the text has the words.
says() {
    case "$2" in
    *"$3"*) ok "$1" ;;
    *) bad "$1" ;;
    esac
}
summary() {
    echo
    echo "== summary: $fails failed"
    [ "$fails" = 0 ]
}

if command -v dnf >/dev/null; then DIST=rpm; else DIST=deb; fi

# Installs the packages of sysdeck that were copied in, the tools that read what the policy said,
# and whatever else is named. The policy is left as the package leaves it.
install_sysdeck() {
    if [ "$DIST" = rpm ]; then
        dnf -y install epel-release >/dev/null 2>&1
        dnf -y install ./sysdeck-0*.rpm ./sysdeck-selinux-*.rpm >/tmp/install.out 2>&1 || tail -5 /tmp/install.out
        dnf -y install audit policycoreutils-python-utils "$@" >/tmp/tools.out 2>&1 || tail -3 /tmp/tools.out
        systemctl start auditd >/dev/null 2>&1
    else
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -qq >/dev/null 2>&1
        apt-get install -y -qq ./sysdeck_*.deb >/tmp/install.out 2>&1 || tail -5 /tmp/install.out
        apt-get install -y -qq apparmor apparmor-utils auditd "$@" >/tmp/tools.out 2>&1 || tail -3 /tmp/tools.out
        systemctl enable --now auditd >/dev/null 2>&1
    fi
    note "systemd $(systemctl --version | head -1 | cut -d' ' -f2), kernel $(uname -r)"
    policy_is_enforced
    forget_denials
}

# The policy of the package is what rules: SELinux enforcing with our modules, or our profiles of
# AppArmor loaded and every one of them in enforce.
policy_is_enforced() {
    if [ "$DIST" = rpm ]; then
        check "SELinux is enforcing" test "$(getenforce)" = Enforcing
        check "the modules of sysdeck are loaded" sh -c "semodule -l | grep -qx sysdeck && semodule -l | grep -qx sysdeck_backups"
    else
        # The profiles that `aa-status` lists, each under the mode it is in.
        modes=$(aa-status 2>/dev/null | awk '
            /profiles are in enforce mode/ { mode = "enforce"; next }
            /profiles are in / { mode = "other"; next }
            /processes / { mode = ""; next }
            mode != "" && /sysdeck-/ { print mode }')
        loaded=$(printf '%s\n' "$modes" | grep -c .)
        relaxed=$(printf '%s\n' "$modes" | grep -c other)
        note "profiles of sysdeck loaded: $loaded; not in enforce: $relaxed"
        check "the profiles of sysdeck are loaded" test "$loaded" -gt 0
        check "every profile of sysdeck is in enforce" test "$relaxed" = 0
    fi
}

# What the policy refused to sysdeck since `forget_denials`, one line for each kind.
forget_denials() {
    if [ "$DIST" = rpm ]; then date '+%m/%d/%Y %H:%M:%S' >/tmp/denials-since; else : >/var/log/audit/audit.log; fi
}
denials() {
    if [ "$DIST" = rpm ]; then
        # shellcheck disable=SC2046
        ausearch -m avc,user_avc -ts $(cat /tmp/denials-since) </dev/null 2>/dev/null | grep 'avc:  denied' | grep sysdeck |
            sed -E 's/.*avc: *//; s/ pid=[0-9]+//; s/ ino=[0-9]+//' | sort | uniq -c
    else
        grep -h 'apparmor="DENIED"' /var/log/audit/audit.log | grep 'profile="sysdeck' |
            grep -o 'operation="[^"]*".*' | sed -E 's/ pid=[0-9]+//; s/ fsuid.*//' | sort | uniq -c
    fi
}
nothing_was_denied() {
    if [ -z "$(denials)" ]; then
        ok "the policy refused nothing ($1)"
    else
        bad "the policy refused something ($1)"
        denials | cut -c1-220 | head -20
    fi
}

# The label of the main process of a unit: a profile of AppArmor or a context of SELinux.
label_of() {
    pid=$(systemctl show -p MainPID --value "$1")
    tr -d '\0' <"/proc/$pid/attr/current" 2>/dev/null
}
# Whether a label is one of ours and is enforced.
is_confined() {
    case "$1" in
    *unconfined* | *init_t* | "" | *complain*) return 1 ;;
    esac
    return 0
}
