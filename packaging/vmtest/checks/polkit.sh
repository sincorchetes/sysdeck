#!/bin/bash
# The details of a question, with the polkit of the distribution (M4 of
# docs/design/security-audit.md): a service that asks about a caller who is not root gives polkit
# what the question is about, polkit takes it from the service (the owner of its action), the rules
# see it, and the agent shows the message with each `$(key)` filled in.
. /home/tester/lib.sh

phase install
install_sysdeck
useradd -m alice 2>/dev/null
start_ticks() { awk '{print $22}' "/proc/$1/stat"; }
as_alice() { runuser -u alice -- "$@" 2>&1; }
signal() { as_alice busctl call org.sysdeck.Signals1 /org/sysdeck/Signals1 org.sysdeck.Signals1 Send utsb "$@"; }
renice() { as_alice busctl call org.sysdeck.Priority1 /org/sysdeck/Priority1 org.sysdeck.Priority1 SetNice utib "$@"; }
told_again() { journalctl -q -u "$1" --no-pager | grep -q 'asked again without them'; }

sleep 300 &
target=$!
ticks=$(start_ticks "$target")
# A rule of this check that refuses outright one question, told apart by its details only: the
# signal or the niceness, and the process. Any other question is left to the policy (a password).
cat >/etc/polkit-1/rules.d/00-vmtest-details.rules <<EOF
polkit.addRule(function (action, subject) {
    if (action.lookup("pid") != "$target") { return; }
    if (action.id == "org.sysdeck.processes.signal" && action.lookup("signal") == "SIGTERM") {
        return polkit.Result.NO;
    }
    if (action.id == "org.sysdeck.processes.set-priority" && action.lookup("nice") == "10") {
        return polkit.Result.NO;
    }
});
EOF
systemctl restart polkit
sleep 2

phase "a signal to a process of root, asked by another user"
other=$(signal "$target" "$ticks" SIGHUP false)
note "SIGHUP: $other"
says "a question the rule does not name wants a password" "$other" "authentication is required"
out=$(signal "$target" "$ticks" SIGTERM false)
note "SIGTERM: $out"
case "$out" in
*"authentication is required"*) bad "the rule did not see the signal and the process" ;;
"") bad "the call did not fail" ;;
*) ok "the rule saw the signal and the process, and refused that one" ;;
esac
check "the process was not signalled" kill -0 "$target"
refused "the service did not have to ask again without them" told_again sysdeck-signalsd

phase "a niceness for a process of root, asked by another user"
other=$(renice "$target" "$ticks" 5 false)
note "nice 5: $other"
says "a question the rule does not name wants a password" "$other" "authentication is required"
out=$(renice "$target" "$ticks" 10 false)
note "nice 10: $out"
case "$out" in
*"authentication is required"*) bad "the rule did not see the niceness and the process" ;;
"") bad "the call did not fail" ;;
*) ok "the rule saw the niceness and the process, and refused that one" ;;
esac
check "the niceness was not changed" test "$(ps -o ni= -p "$target" | tr -d ' ')" = 0
refused "the service did not have to ask again without them" told_again sysdeck-priorityd

phase "what the agent shows"
# The agent of this check answers for the very process that asks: the shell starts it for itself
# and then becomes busctl, which keeps its pid and its start time. It is given no password.
cat >/usr/local/bin/vmtest-ask <<EOF
#!/bin/bash
pkttyagent --process \$\$ &
sleep 2
exec busctl call org.sysdeck.Signals1 /org/sysdeck/Signals1 org.sysdeck.Signals1 \
    Send utsb $target $ticks SIGHUP true
EOF
chmod 0755 /usr/local/bin/vmtest-ask
if command -v pkttyagent >/dev/null; then
    shown=$(runuser -u alice -- timeout 30 script -qec /usr/local/bin/vmtest-ask /dev/null </dev/null 2>&1 | tr -d '\r')
    printf '%s\n' "$shown" | grep -v '^$' | head -6 | sed 's/^/   /'
    says "the message names the signal and the process" "$shown" "to send SIGHUP to process $target,"
    refused "no key is left unfilled" sh -c "printf '%s' \"\$1\" | grep -q '\\\$('" _ "$shown"
    check "the process was still not signalled" kill -0 "$target"
else
    echo "SKIP: there is no pkttyagent on this machine"
fi
kill "$target" 2>/dev/null

rm -f /etc/polkit-1/rules.d/00-vmtest-details.rules
nothing_was_denied "the questions to polkit"
summary
