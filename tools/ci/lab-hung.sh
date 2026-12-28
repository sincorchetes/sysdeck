#!/bin/sh
# A LABORATORY, NOT TO BE MERGED. Runs the tests of the two crates where a test did not end on a
# runner, many times, and looks into any test that goes on for too long.
#
#   tools/ci/lab-hung.sh ROUNDS AT_ONCE
#
# A test that has been seen for LIMIT seconds is taken as one that will not end: where each of
# its threads is (gdb), what it has open, and what it started are printed, and it is killed. It
# stops after ENOUGH of them, and ends with a failure if any was found, so that the run is easy
# to tell apart.
#
# Everything is read from /proc: the `ps` of a runner does not start inside the shell of devenv.
set -u
cd "$(dirname "$0")/../.."

rounds=${1:-40}
at_once=${2:-4}
LIMIT=45
ENOUGH=3
seen=$(mktemp -d)
gdb=$(command -v gdb)

threads_of() {
    for task in "/proc/$1/task"/*; do
        [ -d "$task" ] || continue
        printf '%s %s state=%s wchan=%s syscall=%s\n' \
            "${task##*/}" \
            "$(cat "$task/comm" 2> /dev/null)" \
            "$(sed 's/^.*) //' "$task/stat" 2> /dev/null | cut -d' ' -f1)" \
            "$(sudo cat "$task/wchan" 2> /dev/null)" \
            "$(sudo cat "$task/syscall" 2> /dev/null | cut -d' ' -f1-4)"
    done
}

children_of() {
    cat "/proc/$1/task"/*/children 2> /dev/null | tr ' ' '\n' | grep -E '^[0-9]+$'
}

stack_of() {
    sudo "$gdb" -batch -p "$1" -ex 'set pagination off' -ex 'thread apply all bt 60' 2>&1 |
        grep -vE '^(\[New LWP|warning: |Reading symbols|Download failed)' | tail -n 500
}

look_into() {
    pid=$1
    age=$2
    echo "::group::A TEST THAT DOES NOT END: pid $pid, seen for $age seconds"
    echo "--- what it is"
    tr '\0' ' ' < "/proc/$pid/cmdline"
    echo
    echo "--- its threads, as the kernel has them"
    threads_of "$pid"
    echo "--- what it has open"
    sudo ls -l "/proc/$pid/fd" 2>&1
    echo "--- where each thread is"
    stack_of "$pid"
    for child in $(children_of "$pid"); do
        echo "--- what it started: pid $child"
        tr '\0' ' ' < "/proc/$child/cmdline"
        echo
        threads_of "$child"
        sudo ls -l "/proc/$child/fd" 2>&1
        stack_of "$child" | tail -n 60
    done
    echo "::endgroup::"
}

watch() {
    while :; do
        now=$(date +%s)
        for dir in /proc/[0-9]*; do
            pid=${dir##*/}
            comm=$(cat "$dir/comm" 2> /dev/null) || continue
            case "$comm" in
                sysdeck_keyring* | sysdeck_clipboa*) ;;
                *) continue ;;
            esac
            [ -e "$seen/$pid" ] && continue
            if [ ! -e "$seen/first.$pid" ]; then
                echo "$now" > "$seen/first.$pid"
                continue
            fi
            age=$((now - $(cat "$seen/first.$pid")))
            [ "$age" -ge "$LIMIT" ] || continue
            : > "$seen/$pid"
            look_into "$pid" "$age"
            kill -KILL "$pid" 2> /dev/null
        done
        sleep 5
    done
}

found() {
    find "$seen" -maxdepth 1 -type f -name '[0-9]*' | wc -l
}

watch &
watcher=$!
trap 'kill "$watcher" 2> /dev/null; rm -rf "$seen"' EXIT

round=0
red=0
while [ "$round" -lt "$rounds" ] && [ "$(found)" -lt "$ENOUGH" ]; do
    round=$((round + 1))
    if ! cargo nextest run -p sysdeck-keyringd -p sysdeck-clipboard-search \
        --profile lab -j "$at_once" --failure-output final > "$seen/round.log" 2>&1; then
        red=$((red + 1))
        echo "round $round: not green"
        echo "::group::what the test wrote last, round $round"
        tail -n 260 "$seen/round.log" | cut -c1-700
        echo "::endgroup::"
        grep -E '^ +(FAIL|TIMEOUT|SIGKILL|SIGABRT|ABORT|LEAK)' "$seen/round.log" | sort -u | head -n 12
        grep -E 'panicked at' -A 3 "$seen/round.log" | head -n 24
    fi
done

count=$(found)
echo "rounds: $round, at once: $at_once, not green: $red, tests that did not end: $count"
[ "$count" -eq 0 ]
