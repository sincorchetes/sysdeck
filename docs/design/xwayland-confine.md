# Confining `xwayland-satellite` and `Xwayland`

Working document, started 2026-12-24 after the audit of the integration of `xwayland-satellite`
(`compositor.md`, "On demand"). **The confinement of what is written is built and off by default**
(`programs.sysdeck.wm.xwayland.confine.enable`, below); reading is not held back yet. This file says
what was found, how to measure what the two programs need, what is built, and what is not decided.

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
- **Nothing of `$HOME` was read.** It looked for `~/.drirc` and the cursor theme in the home and
  they were not there, so a profile that denies the home would not have changed this scenario.
- **Not seen here, expected on a card:** `/dev/dri/renderD*`, the driver of the card
  (`iris`, `radeonsi`, `nouveau`, the proprietary one: `/dev/nvidia*`, `/proc/driver/nvidia`), the
  Vulkan loader and its ICD files, and, the one to watch, **the cache of shaders of Mesa in
  `$HOME`** (`~/.cache/mesa_shader_cache`), which would be a write in the home.

## What a real card measured (2026-12-24, laptop with Intel Xe, Mesa 26, `glxgears` at 60 FPS)

The satellite was run by hand under the tracer, not nested in `sysdeck-wm`, so the sockets of the
display were bound by it and not lent. Read from its summary (the 35 accesses that are relative to a
descriptor are not told by `strace`, so the list can be short):

- **Writes:** `~/.cache/mesa_shader_cache/<xx>/<hash>.tmp` made and renamed, and its `index`;
  `/run/user/<uid>/xwls-2`, its lock and `server-1.xkm` (made and removed); `/dev/dri/renderD128`
  opened to write; `/dev/tty`. **The cache of shaders was the only write in `$HOME`.**
- **Reads:** `/dev/dri/{card0,renderD128}`, `/sys/dev/char/226:*`, `/sys/devices/pci…/{vendor,device,…}`,
  `/sys/devices/system/cpu/cpu*/cpu_capacity`, `/proc/meminfo`, `/proc/self/maps`,
  `/proc/sys/dev/xe/observation_paranoid` (the driver `xe`), `/run/opengl-driver/…` (links into the
  store), 53 packages of the store. `/proc/<pid>/{cmdline,environ}` were read, and which process
  read them of which is **not known yet**.
- **Sockets:** the compositor, `xwls-2`, `/var/run/nscd/socket`; none of the network.
- **Programs:** `xkbcomp` twice, through `sh`.
- Of the home, only the path to the folder it was run from was walked (taken to be the working
  directory; not checked).

## What is built

`sysdeck-xwayland-confine [--folder PATH]… [--device PATH]… [--socket PATH]… PROGRAM [ARGUMENTS]…` (crate
`sysdeck-xwayland-confine`; the table of `sysdeck-cli`, so `-h` and `--version` work). With
`programs.sysdeck.wm.xwayland.confine.enable` the module gives the compositor, as `SYSDECK_WM_XWAYLAND`,
a script that runs it in front of the satellite (the compositor starts one program with the display
and the sockets as arguments, so the real one is added by the script). It:

1. Makes `$XDG_RUNTIME_DIR/sysdeck-xwayland` (`0700`, the user's, never a link: `private.rs` looks at it
   with `lstat`) and gives that to the program as its `XDG_RUNTIME_DIR`. Its sockets (`xwls-N`) and
   the keymaps of `xkbcomp` go there, not among the sockets of the session (Wayland, D-Bus, PipeWire,
   the keyring), which it can then no longer make or remove. `WAYLAND_DISPLAY` is given as the whole
   path to the socket of the compositor: `wayland-client` 0.31 takes a whole path as it is
   (`conn.rs:73`, read, not assumed). A name with `/` or `..` is no plan.
2. Confines itself with `sysdeck-confine::isolate_places` (2026-12-24; it was `confine_places`,
   which the other services still use): besides what is written (below), **it is cut off from what is
   outside it** with Landlock 4 and 6: no TCP socket can be bound or connected, no socket of the
   abstract namespace that a process outside made can be connected to, and no signal can be sent to a
   process outside. The trace found none of the three in use, and its own sockets and children are
   inside, so they are free. **It is not tried against an X program on a real card**, and the kernel
   decides how far it goes: an older one holds back less and the journal says "as far as this kernel's
   Landlock goes". It may write in that folder, in the two
   folders of the cache of Mesa (`mesa_shader_cache`, `mesa_shader_cache_db`) in the place Mesa uses
   (`MESA_SHADER_CACHE_DIR`, `XDG_CACHE_HOME` or `~/.cache`), and, as devices (`write` and `ioctl`,
   which Landlock holds back from every device not named), `/dev/dri`, `/dev/udmabuf`, `/dev/null`
   and the nodes of `/dev` called `nvidia*` (at most 64). Nothing else in `$HOME`, `/tmp` or the
   runtime directory of the session. What `--folder` and `--device` add must exist: a mistake is told
   and nothing runs.
3. Takes the place of the process (`exec`); Landlock is inherited by `Xwayland` and `xkbcomp`.

### Sockets by path (2026-12-25)

The bus of the session (`/run/user/<uid>/bus`), systemd, the agent of `ssh`, the keyring and PipeWire are sockets by path. Landlock holds the connection to them back only from its version 9 (`LANDLOCK_ACCESS_FS_RESOLVE_UNIX`), which is in the headers of Linux 7.3 and **not** in those of 6.18 (the audit of 2026-12-24 said 6.18 and was wrong; checked in the headers of the store). The Intel laptop runs 7.3, the desktop 6.18.

- **On a kernel that has it:** `isolate_places` asks for the right and the program may connect only to the `Place::Socket` it is left: the socket of the compositor, its own folder (`$XDG_RUNTIME_DIR/sysdeck-xwayland`, where its X sockets are), `/dev/log` and `/run/nscd/socket` where they exist (what the trace found), and whatever `--socket PATH` adds (it must exist). The bus of the session is out of reach. The journal line says so.
- **On an older kernel:** nothing holds those connections back, the `Place::Socket` are left out (not an error) and the line says "every socket by path … is still open to it". The result of `isolate_places` is `Fully` there all the same, since the kernel has no right to give; `holds_back_path_sockets()` (`sysdeck-confine`) asks the kernel, by making a ruleset that needs the right and dropping it, with no `unsafe`.
- **Tried:** the plan (what is left, with and without what exists), the words, and, in `sysdeck-confine`, a child process that isolates itself with a granted and an ungranted socket. **On a kernel 6.18 only the old-kernel branch runs** (the child says `OLD_KERNEL`): that the others are refused on 7.3 was **not seen**. To see it, run `cargo test -p sysdeck-confine sockets` on a machine with Linux 7.3: there the test demands that the child say `HELD_BACK` (it fails with `OLD_KERNEL` or anything else), and the child connects to a granted socket and is refused one that is not. Then start X programs through the satellite and read the journal for a socket it needed and was not left.
- **Not known:** whether X, Mesa or the driver of a card connect to another socket by path that the trace did not see (`--socket` is for that). `/dev/tty` and the like are files, not sockets.

**It does not run if it cannot confine** (a path that is wrong, a refusal): that was asked for. A
kernel with no Landlock says so in the journal and runs the program unconfined, like the other
programs that confine themselves.

**`/dev/null` was a finding of the tests:** Landlock does not let a program open it for writing
unless it is named, so a confined program could not even redirect to it.

`/dev/tty` is **not** left: the trace opened it, but a terminal is the user's and X is not known to
need it (to be confirmed on real hardware: if X does not start, the journal of the compositor says why).

## Not decided yet

- **Reading.** Only what is written is held back. The home can still be read by X. The trace says
  almost nothing of it is needed, but a profile that reads only the store, `/sys`, `/proc`, `/dev`
  and a few of `/etc` waits for more measures (Vulkan, Steam, Electron, a card of NVIDIA, the
  35 accesses that were not told).
- Which process reads `/proc/<pid>/environ`, before `/proc` is opened or not.
- The caches of other drivers: `~/.nv`, `~/.cache/nvidia`, `~/.cache/radv_builtin_shaders`. They go
  in `extraFolders` until they are measured.
- Whether a filter of system calls goes with it (the satellite and Xwayland need the calls of a
  graphics client, and the list is long): measured the same way, later.
- `-auth` with a cookie for each session and `-nolisten`: the display already refuses other users
  (`xwayland-sockets.nix`), so the cookie would be a second lock.

## A card of NVIDIA, measured

The guest `nix/vm/nvidia-guest.nix` has the RTX 4060 Ti passed through, the open kernel modules
(620.73.04) and the confinement on. With the default profile, no extra folder and no extra device:

- `glxinfo` through the confined satellite: direct rendering, `NVIDIA GeForce RTX 4060 Ti`,
  OpenGL 4.6.
- `glxgears` for five seconds: 60.6 FPS.
- No refusal in the journal (`Permission denied`, `EACCES`, `Operation not permitted`), and the
  line that says what the program can write is there.

Not measured yet: Vulkan, Steam, a game, and the caches in `~/.nv` and `~/.cache/nvidia` that the
clients of the driver write (the clients are not confined, only the satellite and Xwayland are).
The screen is a made-up EDID, so nothing was measured about tearing or real monitors.

`vkcube --c 300` (Vulkan on the card, through Xwayland) also ran to its end with the default
profile and no refusal in the journal; `vulkaninfo` names the driver 620.73.04. How the guest is
driven is in `nix/vm/README.md`.
