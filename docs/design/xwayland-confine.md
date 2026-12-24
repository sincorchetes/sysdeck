# Confining `xwayland-satellite` and `Xwayland`

Working document, started 2026-12-24 after the audit of the integration of `xwayland-satellite`
(`compositor.md`, "On demand"). **Nothing is confined yet.** This file says what was found, how to
measure what the two programs need, and what is decided and what is not.

## Why

`sysdeck-wm` starts `xwayland-satellite` with a plain `Command` (`xwayland.rs`): no Landlock, no
filter of system calls, no unit. The satellite starts `Xwayland` itself (`lib.rs:87`, `Command::new`
in the version 0.8.3 that is used), so a sandbox applied before the `exec` of the satellite is the
sandbox of both. Both run with all the permissions of the user, and an X program that exploits the
X server gets the home of the user. X11 has no isolation inside (every X client sees the keys and
windows of the others: documented in `compositor.md`), so this is about what the X server itself can
reach, not about the X clients among them.

## What is not possible, and what follows

- **Landlock has no mode that only records.** It restricts or it does not. So the profile is first
  *measured* (below) and only then written.
- **`sysdeck-wm` has `unsafe_code = forbid`, and `Command::pre_exec` is `unsafe`.** The confinement
  cannot go in the compositor. It goes in a small program of its own that applies Landlock with
  `sysdeck-confine` and then `exec`s the satellite with `CommandExt::exec`, which is safe.
- **If the list of paths is short, X stops starting.** The failure is "no X for the session" (the
  compositor already gives X up after five quick stops and tells the programs there is none), not a
  broken session. Even so the option will start off (`programs.sysdeck.wm.xwayland.confine`).

## How to measure (step 1, built 2026-12-24)

`tools/xwayland-trace/tracer.sh` runs the satellite, and the X server it starts, under `strace -f -ff`
(one file for each process, only the calls with a file name, `connect`, `bind` and `execve`), and
`tools/xwayland-trace/summarize.py` says what was run, what was written, which sockets were used,
what was read outside the store of Nix and which packages of the store were read, and what was looked
for and was not there. `nix/tests/xwayland-trace.nix` does it in a virtual machine (the compositor
nested in cage, `xdpyinfo`, `xprop` and `xterm`), prints the summary and keeps it and the traces.

**What a virtual machine cannot say:** it has no real card (the satellite says "glamor is not
available" there, and the drivers are the software ones). What a card, Mesa and Vulkan need has to be
measured on real hardware.

**On real hardware, one command** (nested in your session, so it uses the real card; use X programs
for a while in the window that opens, a game and Steam among them, and close it):

```
nix-shell -p strace python3 --run 'SYSDECK_XWAYLAND_REAL="$SYSDECK_WM_XWAYLAND" SYSDECK_WM_XWAYLAND="$PWD/tools/xwayland-trace/tracer.sh" sysdeck-wm foot'
python3 tools/xwayland-trace/summarize.py /tmp/sysdeck-xwayland-trace > xwayland-trace-summary.txt
```

It slows the programs a little and writes some megabytes in `/tmp/sysdeck-xwayland-trace` (`700`):
delete it afterwards. The summary has paths and the names of packages, no content of any file;
read it before sharing it.

## What the virtual machine measured (2026-12-24, satellite 0.8.3, Xwayland 24.1.15, software GL)

- **Writes:** `/run/user/<uid>/xwls-1` and its lock (the private Wayland socket of the satellite for
  Xwayland), `/run/user/<uid>/server-1.xkm` (made and removed by `xkbcomp`), and what is opened to
  write: `/dev/dri/card0`, `/dev/udmabuf`, `/dev/tty`.
- **Sockets:** connects to the socket of the compositor, binds and connects to its own `xwls-1`,
  `/dev/log`, `/var/run/nscd/socket`. The two sockets of the display come as inherited descriptors
  (`-listenfd`), so no path of `/tmp/.X11-unix` is opened by them.
- **Programs run:** `xkbcomp` twice, through `/bin/sh` (`/run/current-system/sw/bin/sh`).
- **Reads outside the store:** `/dev/dri`, `/run/opengl-driver/lib` (Mesa and `gbm`), `/sys/dev/char`
  and `/sys/devices/pci…` (to tell the card), `/proc/<pid>/{cmdline,environ}`, `/proc/self/{exe,maps}`,
  the archive of locales; 52 packages of the store (Mesa, libX11, libxcb, pixman, xkeyboard-config…).
- **Nothing of `$HOME` was read.** It looked for `~/.drirc` and the cursor theme and was refused
  nothing because nothing was denied: a profile that denies the home is possible for this scenario.
- **Not seen here, expected on a card:** `/dev/dri/renderD*`, the driver of the card
  (`iris`, `radeonsi`, `nouveau`, the proprietary one: `/dev/nvidia*`, `/proc/driver/nvidia`), the
  Vulkan loader and its ICD files, and, the one to watch, **the cache of shaders of Mesa in
  `$HOME`** (`~/.cache/mesa_shader_cache`), which would be a write in the home.

## Not decided yet

- The paths of the profile: after the run on real hardware. The store of Nix is read as a whole
  (the paths change with every update of Mesa), so the profile is wide in what it reads and its value
  is in what it denies: the home, `/etc` beyond what is needed, and writing anywhere but the few places
  above.
- Whether a filter of system calls goes with it (the satellite and Xwayland need the calls of a
  graphics client, and the list is long): measured the same way, later.
- Whether the cache of shaders gets a folder of its own to write in, or the shader cache of Xwayland is
  turned off.
