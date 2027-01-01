#!/bin/bash
# The login manager as its package leaves it (packaging/login): the kiosk shows the greeter on the
# screen of the machine, in the domains or under the profiles of the package, and a person at the
# keyboard (type.py) is refused with a wrong password and as root, and logs in with the right one, as
# the user, on seat0. Closing the session brings the screen back. What nix/tests/login.nix does on
# NixOS, here on the distribution.
# shellcheck source=lib.sh
. ./lib.sh

phase install
install_sysdeck
if [ "$DIST" = rpm ]; then
    dnf -y install ./sysdeck-login-*.rpm >/tmp/login.out 2>&1 || tail -5 /tmp/login.out
    check "the modules of the login manager are loaded" sh -c "semodule -l | grep -qx sysdeck_login && semodule -l | grep -qx sysdeck_kiosk"
else
    apt-get install -y -qq ./sysdeck-login_*.deb >/tmp/login.out 2>&1 || tail -5 /tmp/login.out
fi
check "the login package is installed" test -x /usr/libexec/sysdeck-login/sysdeck-entryd
check "the machine has a screen" sh -c 'ls /dev/dri/card* >/dev/null'

# A user with a group besides her own, and a session that only writes down who runs it and where.
groupadd marker-group
useradd -m -G marker-group alice
echo 'alice:secret-of-alice' | chpasswd
echo 'root:secret-of-root' | chpasswd
cat >/usr/local/bin/marker-session <<'EOF'
#!/bin/sh
{
    id -un
    id -Gn
    id -Z 2>/dev/null || echo no-selinux
    loginctl show-session "$XDG_SESSION_ID" -p Seat -p TTY -p Type -p Class --value | tr '\n' ' '
    echo
    echo "$XDG_RUNTIME_DIR"
} >/tmp/session-info
exec sleep 1000
EOF
chmod 755 /usr/local/bin/marker-session
mkdir -p /usr/share/wayland-sessions
printf '[Desktop Entry]\nName=Marker\nType=Application\nExec=/usr/local/bin/marker-session\n' \
    >/usr/share/wayland-sessions/marker.desktop

phase "the screen"
forget_denials
systemctl enable --force sysdeck-entryd >/dev/null 2>&1
systemctl start sysdeck-entryd
greeter_is_up() {
    for _ in $(seq 60); do
        pgrep -u sysdeck-greeter -f '^[^ ]*sysdeck-softwindow' >/dev/null && return 0
        sleep 1
    done
    return 1
}
check "the greeter comes up" greeter_is_up
sleep 10
check "the kiosk runs as the user of the greeter" pgrep -u sysdeck-greeter -x sysdeck-kiosk
check "the greeter unit is active" systemctl is-active sysdeck-greeter.service
kiosk=$(pgrep -u sysdeck-greeter -x sysdeck-kiosk | head -1)
window=$(pgrep -u sysdeck-greeter -f '^[^ ]*sysdeck-softwindow' | head -1)
label() { tr -d '\0' <"/proc/$1/attr/current" 2>/dev/null; }
note "entryd: $(label_of sysdeck-entryd.service); kiosk: $(label "$kiosk"); window: $(label "$window")"
if [ "$DIST" = rpm ]; then
    says "the supervisor is in its domain" "$(label_of sysdeck-entryd.service)" sysdeck_entryd_t
    says "the kiosk is in its domain" "$(label "$kiosk")" sysdeck_kiosk_t
    says "the window is in its domain" "$(label "$window")" sysdeck_kiosk_client_t
else
    says "the supervisor is under its profile" "$(label_of sysdeck-entryd.service)" "sysdeck-entryd (enforce)"
fi

refused_in_journal() {
    # type.py USER, then PASSWORD; passes if the journal says the login was refused.
    words="login of .$1.: refused"
    before=$(journalctl -b --no-pager | grep -c "$words")
    python3 ./type.py "$1\n"
    sleep 3
    python3 ./type.py "$2\n"
    for _ in $(seq 30); do
        [ "$(journalctl -b --no-pager | grep -c "$words")" -gt "$before" ] && return 0
        sleep 1
    done
    return 1
}

phase "refused"
check "a wrong password is refused" refused_in_journal alice wrong-password
sleep 3
check "root is refused with its right password" refused_in_journal root secret-of-root
sleep 3
refused "nobody was logged in" sh -c 'loginctl list-sessions --no-legend | grep -qw -e alice -e root'

phase "logged in"
python3 ./type.py 'alice\n'
sleep 3
python3 ./type.py 'secret-of-alice\n'
sleep 5
python3 ./type.py '\n'
for _ in $(seq 30); do
    [ -s /tmp/session-info ] && break
    sleep 1
done
info=$(cat /tmp/session-info 2>/dev/null)
note "the session said: $(echo "$info" | tr '\n' '|')"
says "the session runs as alice" "$(echo "$info" | sed -n 1p)" alice
says "with her groups" "$(echo "$info" | sed -n 2p)" marker-group
says "on seat0 and tty1, wayland, of class user" "$(echo "$info" | sed -n 4p)" "seat0 tty1 wayland user"
says "with its runtime folder" "$(echo "$info" | sed -n 5p)" "/run/user/$(id -u alice)"
if [ "$DIST" = rpm ]; then
    refused "in the context of the user, not the one of the login manager" sh -c "sed -n 3p /tmp/session-info | grep -q -e xdm_t -e sysdeck_"
fi

phase "logged out"
session=$(loginctl list-sessions --no-legend | awk '$3 == "alice" && $4 == "seat0" { print $1 }' | head -1)
check "the session is on seat0" test -n "$session"
pkill -u alice -x sleep
greeter_comes_back() {
    for _ in $(seq 60); do
        pgrep -u alice -x sleep >/dev/null || { pgrep -u sysdeck-greeter -x sysdeck-kiosk >/dev/null && return 0; }
        sleep 1
    done
    return 1
}
check "the screen comes back when the session ends" greeter_comes_back
refused "the greeter unit refused no call" sh -c "journalctl -b -u sysdeck-greeter --no-pager | grep -qiE 'not permitted|EPERM'"
nothing_was_denied "the login manager"
summary
