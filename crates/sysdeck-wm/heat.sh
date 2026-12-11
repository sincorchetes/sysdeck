#!/bin/sh
# What heats the machine: temperature, fans, how long the graphics card sleeps and who uses the
# processor, over 30 seconds. It only reads, and needs no root. Run it with the machine left
# alone, in each desktop to be compared:  sh crates/sysdeck-wm/heat.sh
seconds=30

read_file() { cat "$1" 2>/dev/null || echo '?'; }

residency() {
    for gt in /sys/class/drm/card[0-9]/device/tile[0-9]/gt[0-9]/gtidle/idle_residency_ms \
        /sys/class/drm/card[0-9]/gt/gt[0-9]/rc6_residency_ms; do
        [ -r "$gt" ] && echo "$gt $(cat "$gt")"
    done
}

echo "session: ${XDG_CURRENT_DESKTOP:-none} ${XDG_SESSION_TYPE:-}"
echo "platform_profile: $(read_file /sys/firmware/acpi/platform_profile)"
echo "governor: $(read_file /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)"
echo "preference: $(read_file /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference)"

before=$(residency)
echo "measuring for $seconds seconds, do not touch anything..."
sleep "$seconds"
after=$(residency)

# Share of the time each part of the graphics card was asleep: low means it is kept busy.
if [ -n "$before" ]; then
    printf '%s\n' "$after" | while read -r path now; do
        was=$(printf '%s\n' "$before" | awk -v path="$path" '$1 == path { print $2 }')
        echo "gpu asleep $(((now - was) / (seconds * 10)))% $path"
    done
else
    echo "gpu asleep: not told by this driver"
fi

for chip in /sys/class/hwmon/hwmon*; do
    name=$(read_file "$chip/name")
    for input in "$chip"/temp1_input "$chip"/fan*_input "$chip"/power1_input; do
        [ -r "$input" ] && echo "$name ${input##*/} $(read_file "$input")"
    done
done
for supply in /sys/class/power_supply/BAT*; do
    [ -r "$supply/power_now" ] && echo "battery $(read_file "$supply/status") power_now $(cat "$supply/power_now")"
done

echo "processes using the processor:"
ps -eo pcpu,pid,comm --sort=-pcpu | head -n 8
