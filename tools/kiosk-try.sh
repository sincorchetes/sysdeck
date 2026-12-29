#!/bin/sh
# The first try of `sysdeck-kiosk --serve` on a real machine, with everything it says kept in one folder
# and one file to send back (docs/design/kiosk.md, "Trying it on a machine").
#
#   tools/kiosk-try.sh [--card /dev/dri/cardN] [--seconds N] [--force]
#
# Run it from a text console (Ctrl+Alt+F3) that you logged into as yourself: not as root, not from a
# graphical session, and without `sudo`. It is what the login screen does: the card and the keys come from
# logind, and the window is a shell that stands where the greeter will be.
#
# While it runs (60 seconds unless told), try, in this order and as long as you like:
#   1. type in the window;
#   2. Ctrl+Alt+F2, log in there if you want, and Ctrl+Alt+F3 (this console) to come back;
#   3. plug or unplug a monitor, if you have one;
#   4. `systemctl suspend` from another console, and wake it up (this is the one that is not known).
# It ends by itself. If the screen is stuck, Ctrl+Alt+F2, log in, and `pkill -f sysdeck-kiosk-try`.
#
# SYSDECK_KIOSK and SYSDECK_SOFTWINDOW say which programs to run (the ones in PATH by default).
set -eu

card=""
seconds=60
force=no
kiosk=${SYSDECK_KIOSK:-sysdeck-kiosk}
softwindow=${SYSDECK_SOFTWINDOW:-sysdeck-softwindow}

die() {
    echo "kiosk-try: $*" >&2
    exit 2
}

while [ $# -gt 0 ]; do
    case $1 in
        --card) [ $# -ge 2 ] || die "--card needs a device"; card=$2; shift 2 ;;
        --seconds) [ $# -ge 2 ] || die "--seconds needs a number"; seconds=$2; shift 2 ;;
        --force) force=yes; shift ;;
        -h | --help) sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown argument: $1" ;;
    esac
done
case $seconds in '' | *[!0-9]*) die "the seconds are a number" ;; esac
[ "$seconds" -ge 5 ] && [ "$seconds" -le 3600 ] || die "the seconds are 5 to 3600"

# --- Before anything: where it is run from ---------------------------------------------------------

if [ "$force" = no ]; then
    [ "$(id -u)" -ne 0 ] || die "run it as your user: the login screen has no privilege either (--force to override)"
    [ -z "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] || die "run it from a text console (Ctrl+Alt+F3), not from a graphical session (--force to override)"
fi
command -v "$kiosk" >/dev/null 2>&1 || [ -x "$kiosk" ] || die "no program $kiosk (SYSDECK_KIOSK)"
command -v "$softwindow" >/dev/null 2>&1 || [ -x "$softwindow" ] || die "no program $softwindow (SYSDECK_SOFTWINDOW)"
kiosk=$(command -v "$kiosk" 2>/dev/null || echo "$kiosk")
softwindow=$(command -v "$softwindow" 2>/dev/null || echo "$softwindow")

# The first card that has a connected screen; card0 if none says so.
if [ -z "$card" ]; then
    card=/dev/dri/card0
    for status in /sys/class/drm/card[0-9]*-*/status; do
        [ -r "$status" ] || continue
        if [ "$(cat "$status")" = connected ]; then
            name=${status%/status}
            name=${name##*/}
            card=/dev/dri/${name%%-*}
            break
        fi
    done
fi

out=${SYSDECK_KIOSK_TRY_OUT:-$PWD/sysdeck-kiosk-try-$(date +%Y%m%d-%H%M%S)}
mkdir -p "$out"
echo "kiosk-try: the card is $card; what it says goes to $out" >&2

# --- What the machine is, before the run -----------------------------------------------------------

{
    echo "== date: $(date -Is)"
    echo "== user: $(id)"
    echo "== kernel: $(uname -a)"
    echo "== kiosk: $kiosk"
    echo "== window: $softwindow"
    echo "== session: ${XDG_SESSION_ID:-none} type=${XDG_SESSION_TYPE:-none} vt=${XDG_VTNR:-none}"
    if command -v loginctl >/dev/null 2>&1 && [ -n "${XDG_SESSION_ID:-}" ]; then
        loginctl show-session "$XDG_SESSION_ID" -p Type -p Class -p Active -p State -p Seat -p VTNr 2>&1
    fi
    echo "== /dev/dri"
    ls -l /dev/dri 2>&1
    echo "== /dev/input"
    ls -l /dev/input 2>&1
    echo "== connectors"
    for dir in /sys/class/drm/card[0-9]*-*; do
        [ -d "$dir" ] || continue
        echo "$dir status=$(cat "$dir/status" 2>&1) enabled=$(cat "$dir/enabled" 2>&1)"
        head -n 3 "$dir/modes" 2>/dev/null | sed 's/^/    mode /'
    done
    echo "== drivers"
    for dir in /sys/class/drm/card[0-9]; do
        [ -e "$dir/device/driver" ] && echo "$dir -> $(readlink "$dir/device/driver")"
    done
    echo "== the other users of the card"
    for fd in /proc/[0-9]*/fd/*; do
        case $(readlink "$fd" 2>/dev/null) in /dev/dri/*) echo "$fd $(readlink "$fd")" ;; esac
    done 2>/dev/null | head -n 20
} >"$out/system.txt" 2>&1

# --- The window: a shell, where the greeter will be ---------------------------------------------------

# `sysdeck-softwindow --greeter` runs the program `sysdeck-greeter` that is beside it. Here that is a
# shell, so that there is something to type into, and it writes down what it was given.
client=$out/client
mkdir -p "$client"
cp "$softwindow" "$client/sysdeck-softwindow"
cat >"$client/sysdeck-greeter" <<STUB
#!/bin/sh
echo "kiosk-try: a shell in the window of the greeter. Type; Ctrl+Alt+F2 and back; plug a screen."
ls -l /proc/\$\$/fd > "$out/client-fds.txt" 2>&1
exec "\${SHELL:-/bin/sh}"
STUB
chmod +x "$client/sysdeck-softwindow" "$client/sysdeck-greeter"

# --- The run ------------------------------------------------------------------------------------------

# The pid and its descendants: the kiosk, the window, and the shell.
tree() {
    echo "$1"
    for child in $(pgrep -P "$1" 2>/dev/null || true); do
        tree "$child"
    done
}

# What the kiosk and what it started hold, and what the screens are, at this moment.
sample() {
    {
        echo "== $(date +%T) after $2 s"
        for pid in $(tree "$1"); do
            [ -d "/proc/$pid" ] || continue
            echo "-- $pid $(cat "/proc/$pid/comm" 2>/dev/null) $(grep -E 'VmRSS|Threads' "/proc/$pid/status" 2>/dev/null | tr -s '\t ' ' ' | tr '\n' ' ')"
            # shellcheck disable=SC2012 # the symlinks of the descriptors are what is wanted
            ls -l "/proc/$pid/fd" 2>&1 | sed 's/^/    /'
            if [ "$pid" != "$1" ]; then
                # shellcheck disable=SC2012
                ls -l "/proc/$pid/fd" 2>/dev/null | sed "s/^/$pid /" >>"$out/client-fds-samples.txt"
            fi
        done
        for dir in /sys/class/drm/card[0-9]*-*; do
            [ -d "$dir" ] && echo "screen $dir $(cat "$dir/status" 2>&1) $(cat "$dir/enabled" 2>&1)"
        done
    } >>"$out/samples.txt" 2>&1
}

echo "kiosk-try: in 3 seconds the screen is the kiosk's, for $seconds seconds. Type; Ctrl+Alt+F2 and back;" >&2
echo "kiosk-try: plug or unplug a screen; suspend from another console. It ends by itself." >&2
sleep 3

started=$(date '+%Y-%m-%d %H:%M:%S')
"$kiosk" --serve --card "$card" -- "$client/sysdeck-softwindow" --greeter >"$out/kiosk.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' INT TERM

elapsed=0
: >"$out/samples.txt"
while [ "$elapsed" -lt "$seconds" ] && kill -0 "$pid" 2>/dev/null; do
    sample "$pid" "$elapsed"
    sleep 5
    elapsed=$((elapsed + 5))
done
stopped=no
if kill -0 "$pid" 2>/dev/null; then
    stopped=yes
    kill -TERM "$pid" 2>/dev/null || true
fi
status=0
wait "$pid" || status=$?
trap - INT TERM

# --- What there is to send ----------------------------------------------------------------------------

{
    echo "== connectors after"
    for dir in /sys/class/drm/card[0-9]*-*; do
        [ -d "$dir" ] && echo "$dir status=$(cat "$dir/status" 2>&1) enabled=$(cat "$dir/enabled" 2>&1)"
    done
} >>"$out/system.txt" 2>&1
journalctl -b --no-pager --since "$started" >"$out/journal.txt" 2>&1 || echo "no journal: $(id)" >>"$out/journal.txt"
dmesg 2>&1 | tail -n 400 >"$out/dmesg.txt" || true
# A user who is not in the group of the journal sees only what is theirs, and not what logind and the
# kernel said: the summary says so, with the command that gets it.
journal_hint=no
if grep -qiE 'not seeing messages|no journal' "$out/journal.txt"; then
    journal_hint=yes
fi
pattern='sysdeck-kiosk|logind|libseat|seatd|drm|amdgpu|i915|xe |nouveau|nvidia|virtio_gpu|PM:|suspend|resume|libinput|evdev'
grep -iE "$pattern" "$out/journal.txt" >"$out/journal-relevant.txt" 2>/dev/null || true

{
    echo "kiosk-try summary, $(date -Is)"
    echo "card: $card"
    if [ "$stopped" = yes ]; then
        echo "the kiosk was still running after $elapsed s and was stopped by this script (what wait said: $status)"
    else
        echo "the kiosk ended by itself after $elapsed s, with status $status (0 is the greeter that ended well)"
    fi
    if [ "$journal_hint" = yes ]; then
        echo "the journal could not be read as your user, and it has what logind and the kernel said: run, as"
        echo "    root, journalctl -b --since '$started' -o short-precise > $out/journal-root.txt"
        echo "    and add it to the folder before it is sent"
    fi
    echo "what the kiosk said as a warning or an error (a line with no 'info'):"
    grep -E 'sysdeck-kiosk:' "$out/kiosk.log" | sed 's/^/    /' || echo "    none"
    echo "what it said of the screens:"
    grep -E 'info:' "$out/kiosk.log" | sed 's/^/    /' || echo "    none"
    # What the greeter must not have: the card or a device of input.
    if cat "$out/client-fds-samples.txt" "$out/client-fds.txt" 2>/dev/null | grep -E '/dev/(dri|input)'; then
        echo "LEAK: a program that the kiosk started held the card or a device of input (the lines above)"
    elif [ -s "$out/client-fds-samples.txt" ]; then
        echo "no leak: nothing that the kiosk started held the card or a device of input"
    else
        echo "no program of the kiosk was seen: nothing to say of the leak"
    fi
    echo "samples: $(grep -c '^== ' "$out/samples.txt") (every 5 s)"
    # shellcheck disable=SC2012
    echo "files: $(ls "$out" | tr '\n' ' ')"
} >"$out/summary.txt"

tar czf "$out.tar.gz" -C "$(dirname "$out")" "$(basename "$out")"
cat "$out/summary.txt"
echo
echo "kiosk-try: send $out.tar.gz (or paste summary.txt and kiosk.log)"
