#!/bin/sh
# Runs xwayland-satellite, and the Xwayland it starts, under strace, one file for each process, to
# find out which files, sockets and programs they use (docs/design/xwayland-confine.md). It is what
# `SYSDECK_WM_XWAYLAND` is set to, in the environment of sysdeck-wm:
#
#   nix-shell -p strace
#   SYSDECK_XWAYLAND_REAL=$(command -v xwayland-satellite) \
#   SYSDECK_WM_XWAYLAND=$PWD/tools/xwayland-trace/tracer.sh  <start sysdeck-wm as you do>
#
# Use X programs for a while (a terminal, a game, Steam, a browser), then:
#
#   python3 tools/xwayland-trace/summarize.py /tmp/sysdeck-xwayland-trace
#
# It slows the programs down a little and writes files of some megabytes: for the measurement only.
set -eu
dir="${SYSDECK_XWAYLAND_TRACE_DIR:-/tmp/sysdeck-xwayland-trace}"
real="${SYSDECK_XWAYLAND_REAL:-xwayland-satellite}"
mkdir -p -m 700 "$dir"
exec strace -f -ff -qq -s 200 -e trace=%file,connect,bind,execve -o "$dir/trace" "$real" "$@"
