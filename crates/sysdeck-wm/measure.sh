#!/bin/sh
# Measures sysdeck-wm nested in a Weston with no screen. The numbers are for comparing changes
# on one machine: they say nothing about a real screen, nor about the delay from a key to the
# pixel. Other compositors are not here: sway, tried the same way, never drew a frame.
#
#   cargo build --release --manifest-path crates/sysdeck-wm/Cargo.toml
#   nix shell nixpkgs#weston nixpkgs#foot nixpkgs#mesa-demos \
#       --command sh crates/sysdeck-wm/measure.sh
set -u

wm="$(cd "$(dirname "$0")" && pwd)/target/release/sysdeck-wm"
work="$(mktemp -d)"
export XDG_RUNTIME_DIR="$work/run"
mkdir -m 700 "$XDG_RUNTIME_DIR"
unset DISPLAY WAYLAND_DISPLAY

# What runs inside: LOAD terminals that sit still, or an animation.
cat >"$work/clients.sh" <<'CLIENTS'
#!/bin/sh
if [ "$LOAD" = gears ]; then
    exec stdbuf -oL es2gears_wayland >"$GEARS_LOG" 2>&1
fi
i=0
while [ "$i" -lt "$LOAD" ]; do
    foot sleep 120 >/dev/null 2>&1 &
    i=$((i + 1))
    sleep 0.1
done
wait
CLIENTS

weston --backend=headless --renderer=gl --width=1920 --height=1080 --socket=wl-host \
    --no-config >"$work/weston.log" 2>&1 &
host=$!
sleep 2

# Hundredths of a second of processor used so far.
ticks() { awk '{print $14 + $15}' "/proc/$pid/stat"; }
# Megabytes of one line of the memory summary.
memory() {
    awk -v key="$field:" '$1 == key {printf "%.0f", $2 / 1024}' "/proc/$pid/smaps_rollup"
}

printf '%-6s %6s %7s %11s\n' load cpu_% rss_MB private_MB
for load in 1 10 30 gears; do
    export LOAD="$load" GEARS_LOG="$work/fps.log"
    WAYLAND_DISPLAY=wl-host SYSDECK_WM_TIMINGS=1 SYSDECK_WM_SECONDS=20 \
        "$wm" sh "$work/clients.sh" >"$work/$load.log" 2>&1 &
    pid=$!
    sleep 8
    before=$(ticks)
    sleep 10
    after=$(ticks)
    field=Rss
    rss=$(memory)
    field=Private_Dirty
    private=$(memory)
    # Over 10 seconds, ten hundredths are 1 % of one processor.
    cpu=$(awk -v t=$((after - before)) 'BEGIN {printf "%.1f", t / 10}')
    printf '%-6s %6s %7s %11s\n' "$load" "$cpu" "$rss" "$private"
    wait "$pid"
    grep -h '^sysdeck-wm: frames' "$work/$load.log"
    if [ "$load" = gears ]; then
        grep -h 'FPS' "$GEARS_LOG" | tail -1
    fi
done

kill "$host"
wait 2>/dev/null
echo "logs: $work"
