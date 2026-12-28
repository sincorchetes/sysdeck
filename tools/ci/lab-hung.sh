#!/bin/sh
# A LABORATORY, NOT TO BE MERGED. Runs the tests of the two crates where a test did not end on a
# runner, many times, and looks into any test that goes on for too long.
#
#   tools/ci/lab-hung.sh ROUNDS AT_ONCE
#
# A test that has run for LIMIT seconds is taken as one that will not end: where each of its
# threads is (gdb), what it has open, and what it started are printed, and it is killed. It ends
# with a failure if any test was found so, so that the run is easy to tell apart.
set -u
cd "$(dirname "$0")/../.."

rounds=${1:-40}
at_once=${2:-4}
LIMIT=45
seen=$(mktemp -d)
gdb=$(command -v gdb)

look_into() {
    pid=$1
    age=$2
    echo "::group::A TEST THAT DOES NOT END: pid $pid, $age seconds"
    echo "--- what it is"
    tr '\0' ' ' < "/proc/$pid/cmdline"
    echo
    echo "--- its threads, as the kernel has them"
    ps -L -o tid,stat,wchan:30,comm -p "$pid"
    echo "--- what it started"
    ps -o pid,etimes,stat,args --ppid "$pid"
    echo "--- what it has open"
    ls -l "/proc/$pid/fd" 2>&1
    echo "--- where each thread is"
    sudo "$gdb" -batch -p "$pid" -ex 'set pagination off' -ex 'thread apply all bt 60' 2>&1 | tail -n 600
    echo "::endgroup::"
}

watch() {
    while :; do
        ps -eo pid=,etimes=,comm= | while read -r pid age comm; do
            case "$comm" in
                sysdeck_keyring* | sysdeck_clipboa*) ;;
                *) continue ;;
            esac
            [ "$age" -ge "$LIMIT" ] || continue
            [ -e "$seen/$pid" ] && continue
            : > "$seen/$pid"
            look_into "$pid" "$age"
            kill -KILL "$pid" 2> /dev/null
        done
        sleep 5
    done
}

watch &
watcher=$!
trap 'kill "$watcher" 2> /dev/null; rm -rf "$seen"' EXIT

round=0
red=0
while [ "$round" -lt "$rounds" ]; do
    round=$((round + 1))
    if ! cargo nextest run -p sysdeck-keyringd -p sysdeck-clipboard-search \
        --profile lab -j "$at_once" > "$seen/round.log" 2>&1; then
        red=$((red + 1))
        echo "round $round: not green"
        grep -E '^ +(FAIL|TIMEOUT|SIGKILL|SIGABRT|ABORT|LEAK)' "$seen/round.log" | sort -u | head -n 12
        grep -E 'panicked at' -A 3 "$seen/round.log" | head -n 24
    fi
done

found=$(find "$seen" -maxdepth 1 -type f -name '[0-9]*' | wc -l)
echo "rounds: $rounds, at once: $at_once, not green: $red, tests that did not end: $found"
[ "$found" -eq 0 ]
