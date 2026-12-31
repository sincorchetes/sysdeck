# The kiosk compositor of the login screen

**`cage` is gone (decided 2026-12-31 by the user):** the kiosk is the only compositor of the login screen, on NixOS and in the packages and `install.sh` of the other distributions, with `sysdeck-softwindow` as the only greeter; `cage` is not supported. This was decided before the gates of steps 5 and 11 below were met: the audit of what is left (step 10) is not closed, and the kiosk has not been tried on Debian 13 or on real hardware. What is below is kept as it was written (`nix/tests/login-software.nix`, named below, is gone too: `nix/tests/login.nix` is that cycle now).

Design, **partly built**: the scanout and the Wayland server exist; the loop that joins them is built and not yet tried on a seat (see "Order of work"). Decided 2026-12-28 by the user: the login screen stops using `cage` and runs on a compositor of ours. The reasons and the list of what to study are in `docs/design/login.md` ("A kiosk compositor of our own"); this file is the design that follows from them, and the plan for the audit that `unsafe` code in the way requires.

## What it is

One binary, `sysdeck-kiosk`, started by `sysdeck-entryd` in place of `greeter-compositor` + `cage`. It owns the output, takes the input, runs **one** client (`sysdeck-softwindow --greeter`, which draws with the CPU) and ends when that client ends, so that the login manager brings the screen back.

It is **not** `sysdeck-wm` cut down by switches. `sysdeck-wm` carries what a login screen must not offer (a tree of windows, layer shell, screen capture, clipboard, lock, color management, a control socket). A kiosk made by turning those off is a kiosk whose safety is a list of things somebody has to remember to keep off. The kiosk is built the other way: it starts from nothing and a global is added only when the client cannot start without it.

## Where the code lives

**Decided 2026-12-29, replacing what this section said before:** the kiosk does **not** stand on `sysdeck-compositor` (the fork of Smithay) and has **no GL, no EGL, no GBM and no dmabuf**. It stands on `wayland-server` alone (the pure Rust backend that `kiosk-audit.md` read), the `drm` crate for the scanout with dumb buffers (built, measured), `libseat` through logind for the card and the input, and `libinput` for the keys. The reasons: the greeter is a text screen drawn by `sysdeck-softwindow` with the CPU, so there is nothing for a GPU path to do; and the fork's 337 `unsafe` matches, most of them GL, are exactly what the kiosk was meant to leave out of the audit.

- **`sysdeck-kiosk-wayland`** (a crate of the main workspace, `unsafe_code = "forbid"`, the clippy lints of `sysdeck-wm`: no `unwrap`, `expect`, `panic`, indexing or unchecked arithmetic, also in what it does with the bytes of the client). The Wayland server: the closed list of globals, one window, the pictures of the client read with `pread` (never mapped), the keyboard, and the rectangles of damage. **It is a crate of the main workspace on purpose:** its tests run the real window of the greeter against it (`sysdeck-softwindow` is a dev dependency), and a dev dependency of a dependency is not in the lock file of the kiosk, so that lock file stays the list of what is audited.
- **`sysdeck-kiosk`** (a workspace of its own like `sysdeck-wm`, `unsafe_code = "forbid"`, the same lints): the card, the session, the input and the loop that joins them to the server. So far the scanout and its benchmark, which `DumbScanout::present` shares with the server through the `Presenter` trait.
- **Shared with `sysdeck-wm`** only where the code is small, has no policy and is already tested: the monitors file reader (`sysdeck-monitors`), the descriptor limit. Anything shared moves to its own crate first, in its own PR, so the kiosk does not depend on the whole window manager.

## The globals: a closed list

Offered to the one client, written down and checked by a test that connects and lists the registry (so a global added by a change of the fork shows up as a failing test, not as a surprise):

**What is built (2026-12-29)**, exactly five, each at the version in `GLOBALS` of `sysdeck-kiosk-wayland`, and a test that connects and lists the registry fails if there is a sixth:

| Global | Why the client needs it, and what the kiosk does with it |
| --- | --- |
| `wl_compositor` (6) | surfaces. Only the surface of the window is shown; any other is accepted and its buffer is let go at once |
| `xdg_wm_base` (6) | the window. One: a second `xdg_toplevel`, a popup or a positioner is a protocol error that ends the client. A buffer attached before the first `configure` is answered is one too |
| `wl_shm` (1) | the pictures: `Argb8888` and `Xrgb8888`, read with `pread`. A picture that does not fit in its pool, or a file that is shorter than the pool said, is a protocol error and not a `SIGBUS` |
| `wl_seat` (7) | a keyboard and nothing else: a pointer or touch is a protocol error. The keymap is the machine's; the keys come from the machine |
| `wl_output` (4) | the one screen: its mode and scale 1 |

What the greeter that draws with the GPU (`sysdeck-window`) would also have asked for, and the kiosk does not offer because `sysdeck-softwindow` does not need it: `wl_subcompositor`, `xdg_output`, `zwp_linux_dmabuf_v1`, `wp_viewporter`, `wp_fractional_scale_v1`, `wp_presentation`. That greeter does not run in this kiosk; if one day it has to, each is added on its own, with its test.

Never offered: Xwayland or any X, `wlr-layer-shell`, any capture or screencopy, `wlr-foreign-toplevel`, data-control, primary selection, virtual keyboard, input method, output management, session lock, security-context, any socket or protocol that lets a second program drive the screen. There is **no control socket** and no D-Bus name: the kiosk has no API.

The socket of the client is created by the kiosk and handed to the one client by descriptor (`WAYLAND_SOCKET`), so there is no path in `$XDG_RUNTIME_DIR` for anyone else to connect to.

## Behavior

- **One view.** At most one client; its window fills the output. A second `xdg_toplevel` from it is refused. Popups and dialogs of that client are stacked and centered over it.
- **Life of the client.** When the client exits, or dies, or does not map a window within a bound time, the kiosk ends with a status that `sysdeck-entryd` reads as "start the screen again". A client that keeps dying is `sysdeck-entryd`'s concern (back-off already there), not the kiosk's.
- **Outputs.** Decided here: **the same picture on every connected output, each scaled to its own mode** (no output black, none half a screen). Hot-plug adds or removes an output without restarting the client. The `-m last` behavior of `cage` is not kept. Open: mirror versus "the output with the keyboard or the built-in panel"; mirror is the default until a machine with two screens says otherwise.
  **Built 2026-12-29 (mirror, no hot-plug yet), and the size of the picture changed from what is said above:** the picture that the client draws has the size of the **smallest** output (by pixels), and each of the others shows it **scaled up** to its own mode by the nearest pixel, writing again only what changed (`wall.rs`, `scale.rs`). The largest was tried first and failed in the virtual machine: the text of a 5120x2160 picture, scaled down to a 1280x800 screen by the nearest pixel, was not legible (nothing could read it); scaled up, a pixel becomes several and the text stays legible, and the smallest picture is also the least to draw and to copy. It is not as sharp on the larger screen, which is what a login screen can afford; a filter that scales down well is the way to make the largest the picture if it is ever wanted. A different aspect ratio is stretched. Each output gets a CRTC of its own, and one that finds none is left out; an output whose scanout cannot be made is said and left out unless it is the first. Tried in the virtual machine with two screens (`nix/tests/login-kiosk.nix`: qemu's second head is told to be connected with `video=Virtual-2:1024x768e`).
  **Hot-plug (built 2026-12-29):** at each tick of the loop (a second) the kiosk reads what the kernel knows of the connectors (`output::find_all` without `probe`, which is `get_connector` with `force` off: the kernel answers from what it keeps and touches no hardware, so it costs nothing and is not the "re-explore" that is slow). The card is probed only at the start and when the console comes back. If the list of outputs (connector, size of the mode, refresh) is not the one that is shown (`plug.rs`), the wall is made again: the old one is let go first (a CRTC drives one connector), and the new one is made from the outputs that were just read. If the size of the picture changes, the server tells the `wl_output` its new mode and the window its new size (`Kiosk::resize`), and the greeter, which already answers a `configure`, redraws it; if it does not change, nothing is told to the client and the picture that it drew is shown again. A wall that cannot be made is said and left until the outputs change again, so a screen that cannot be used is not tried every second. **With no screen at all** the kiosk says it, keeps the client running and shows nothing (the frames are dropped, as when the console is another's), and shows the picture when one comes. Every output is made again, also those that stayed, so the screens flicker once when one comes or goes. What this does not do: a kernel notification (uevent over netlink) would make a plug seen at once instead of within a second, at the price of a socket and a parser for what the kernel sends; it is not worth it for a login screen, and it can be added if a machine says otherwise. A connector with no hotplug line is polled by the kernel (every ten seconds unless it is told otherwise, which is not checked here), so it is seen later than one that has it; on a real machine that is for the first try to say.
- **Keyboard.** The kiosk takes before the client: the change of virtual console (Ctrl+Alt+F1..F12, through libseat) and nothing else. It forwards **no** compositor shortcut, because the kiosk has none. A key that is not for the client is dropped, never acted on.
- **Seat and session.** `libseat` through logind opens the card and the input devices; the kiosk runs as the unprivileged `sysdeck-greeter` user with no capability. The unit keeps `PAMName=sysdeck-greeter`, tty1, and the SELinux and AppArmor domains of `docs/design/mac-policies.md`, **adjusted** when the kiosk exists (no `greeter-compositor`, no Mesa-for-cage rules we cannot explain, no `signal` to `init_t`, no X sockets).
- **Suspend and resume, GPU loss, two cards.** Taken from `sysdeck-wm`, which already has to solve them; the kiosk shows a black screen and keeps running until the card is back, and ends (to be restarted) if it does not come back within a bound time.

## Unsafe code: where it is and what is done about it

Our own code in the kiosk has **none** (`forbid`), as in `sysdeck-wm`. The `unsafe` that exists is in what the kiosk stands on.

**Since the decision of 2026-12-29 (no fork, no GL) the graph is this**, read from the lock file of the kiosk (`cargo tree -e normal`; the dev dependencies of a dependency are not in it): `drm`, `drm-ffi`, `drm-sys` and `rustix` (the scanout), `wayland-server`, `wayland-backend`, `wayland-protocols` and `wayland-scanner` (the server, which `kiosk-audit.md` read), `wayland-sys` **with none of its features** (no `server`, no `client`, no `dlopen`: the C library is not there), and `xkbcommon` (the keymap); `libseat` and `input` (for libinput) are still to come. Scope 2 below, **the modules of the fork, no longer exists**: what it was for is not in the build. What is left to read is `smallvec` and `rustix` (already listed as not covered), the rest of `wayland-backend` and `wayland-server`, `drm`, `drm-ffi`, `xkbcommon`, and the bindings of libseat and libinput when they are added. What follows in this section is the analysis of the fork, kept as it was measured (2026-12-29, `sysdeck-compositor` rev `e86ad80`), which is why the kiosk no longer stands on it:

- The fork has **337 `unsafe` matches in 85 files**. The largest share is GL calls (`backend/renderer/gles`, one `unsafe` per call into the GL function table); the rest is EGL and GBM (`backend/egl`, `backend/drm`), libseat and udev registration, shm pools (`wayland/shm/pool`, with `SIGBUS` handling), and the `from_raw_fd`/`poll.register` calls of the event loop.
- **Wayland on the server side is the pure-Rust backend**: `cargo tree -e features` shows `wayland-sys` only with `client` and `dlopen` (through `wayland-egl`, pulled by `backend_winit`), **no `server` feature**. So `libwayland-server` (C) is **not** in the build, and it does not need to be: the kiosk does not take `backend_winit`, which also removes `wayland-egl` and the client side of `wayland-sys` from its build. To be confirmed on the kiosk's own lock file.
- **Xwayland and `xwayland-satellite` are not part of the kiosk.** The screen never starts an X server, so there is nothing of theirs to audit; the audit of `xwayland-satellite` stays where it belongs, with any future need to run X programs in `sysdeck-wm`.

### The audit, as decided: everything with `unsafe` in the kiosk's own dependency graph is read

The user's rule (2026-12-29): if there is a risk from `unsafe`, **all** the code of the pieces involved is analyzed and audited, not a sample. The graph is closed by the closed list of features above, so the audit has a size.

1. **Graph.** With the kiosk's lock file, list every crate with `unsafe` (`cargo geiger` or a count by `grep`, both, to compare). Written into `docs/design/kiosk-audit.md` with the version and checksum of each.
2. **Scope, in this order** (what handles input from outside first):
   1. `wayland-backend` (rust backend), `wayland-server`, `wayland-protocols`, `wayland-scanner`: the parser of what the one client sends. **All of it**.
   2. `sysdeck-compositor` modules the kiosk uses: `wayland/shm` (including `pool_sigbus`), `wayland/dmabuf`, `backend/drm`, `backend/egl`, `backend/session/libseat`, `backend/udev`, `backend/libinput`, `utils`, `input`. Modules not in the closed feature list are listed as **excluded and why**, not read.
   3. The bindings: `drm`, `drm-ffi`, `gbm`, `input`, `libseat`, `xkbcommon`, `calloop`, `rustix` (the parts used), `memmap2`.
   4. The C libraries behind them are **not** read (`libdrm`, `libinput`, `libseat`, `mesa`, `libxkbcommon`): they are the distribution's, and the answer to them is the confinement of the process, not our audit.
3. **Method**, per `unsafe`: its invariant written out, who can break it (the client, the card, the kernel, nobody), and a finding with severity when someone can. Same shape as `docs/design/login-audit.md`. Findings that are in the fork are fixed in the fork (its `AGENTS.md`), upstream when it is upstream's.
4. **Who.** The author of the audit is not the author of the kiosk code; the review of `sysdeck-pam` is the model.
5. **Gate.** The kiosk does not replace `cage` on any distribution until the audit of 1 and 2 is closed, with no open finding that the client can trigger.

**Status (2026-12-29).** The pure-Rust server side (2.1) is read and probed in `docs/design/kiosk-audit.md`: no `unsafe` runs on anything a client controls, and two findings the client can trigger were open (a string of length 0 panics the server, F1; descriptors held with no limit, F2). **F1 is fixed** (2026-12-30, finding S-08 of the audit of that day): the fix runs as a patch of `wayland-backend` in `vendor/` for both workspaces, and `sysdeck-kiosk-wayland/src/tests/nulls.rs` fails if it is dropped. F2 is still open.

**Fixed by the audit of 2026-12-30.** S-01: after each `wl_keyboard.enter` the server sends `modifiers`, so the greeter no longer keeps Ctrl and Alt of the chord that switched the console; the window also forgets its modifiers on `leave`. S-02: the scanouts of one card share the page flips they read (`flips.rs`), since one read takes the events of every screen and a scanout that kept only its own left the others to time out and reset the card. S-04: the descriptors that libseat hands out are closed when a device is handed back (a patch of `libseat` in `vendor/`), where each change of console leaked the card and every device of input. S-09: `/dev/input` is listed again once a tick while the kiosk has the console, and what is new is given to libinput (`hotplug.rs`, at most 64 nodes), so a keyboard plugged in at the login screen is read. None of the four was tried on real hardware; S-02 needs two real monitors. Not read yet: `smallvec`, `rustix`, the rest of the backend, and 2.2 and 2.3. It has no second reviewer.

## Order of work

1. This design, and the audit's graph and scope (no code).
2. The audit of the wayland server side (2.1), which does not depend on the kiosk existing and which `sysdeck-wm` already benefits from.
3. **Done 2026-12-29:** the Wayland server, `sysdeck-kiosk-wayland`: the closed list of five globals, one window, the pictures read with `pread`, the keyboard, damage; with tests that list the registry, refuse what is refused, check the pixels that land, and run the real window of the greeter (`sysdeck-softwindow`) against it.
4. **Done 2026-12-29:** the seat. `Session` opens the seat through `libseat` (logind or seatd), waits for the console, opens the card as a descriptor of its own, and says `Enabled` and `Disabled`. `sysdeck-kiosk --through-seat` runs the benchmark of the scanout on a card opened that way, as the login screen will, from a console and with no `sudo`. The binding was read whole (`kiosk-audit.md`, "The seat"), and the test of the real seat uses the `noop` backend of libseat.
5. **Done 2026-12-29:** the keys. `keys.rs` (pure: `Ctrl+Alt+F1` to `F12` ask for a console and are not forwarded, the rest goes to the client as it came) and `libinput.rs` (the thin adapter over the crate `input`, on the devices the seat opens; audit in `kiosk-audit.md`, I1 to I3). `sysdeck-kiosk --keys` prints what arrives, to try it on a real machine.
6. **Done 2026-12-29, not yet tried on a seat:** the loop. `sysdeck-kiosk --serve [--card PATH] -- PROGRAM [ARGUMENT]...` (`serve.rs`) opens the seat, the card and the keys, starts the program with `WAYLAND_SOCKET`, and joins them in one `poll` (the seat, the keys, the server, a tick of a second to look at the client). See "The loop" below.
7. **Done 2026-12-29, in a virtual machine only:** the option of the NixOS module. `programs.sysdeck.login.compositor = "sysdeck-kiosk"` (with `window = "sysdeck-softwindow"`, which an assertion asks for) starts `sysdeck-kiosk --serve` instead of `cage`, with `LimitNOFILE=1024`, `MemoryMax=1G` and `TasksMax=64` in the unit. `nix/tests/login-kiosk.nix` runs the whole cycle of `login.nix` with it on the virtual card of qemu and the logind of the machine (login, session, the screen coming back, the sandbox, text read from the screen), and adds: the limits, what the window was and was not given, and `Ctrl+Alt+F2` and back. The deb, rpm and Arch units still start `cage`.
8. **SELinux: done 2026-12-29, in AlmaLinux 10.3 (enforcing, no denial):** two domains, the kiosk (the card and the keys) and its window (no device), in the module `sysdeck_kiosk`; `COMPOSITOR=kiosk bash packaging/login/install.sh install` puts the kiosk in and `/etc/sysdeck/greeter-compositor` says `kiosk` (`mac-policies.md`, "The kiosk"). **Next:** the AppArmor profile for the kiosk, and the RPM, the deb and the PKGBUILD, which do not carry it yet.
9. **Several outputs and hot-plug: done 2026-12-29 in a virtual machine** (the same picture on every output, scaled up from the smallest; a screen that comes or goes while the client runs; see "Outputs"). **Suspend and resume: the wait for the card is built** (see "The loop"); what a real suspend does to a real card is for the first try on one.
10. The audit of what is left (see "Unsafe code"), with a second reviewer.
11. Try on Debian 13 and AlmaLinux 10 and on real hardware, and only then let go of `cage`.

## Open

- Mirror versus one output (above).
- ~~Whether the kiosk uses the GL renderer at all~~ **Decided 2026-12-29: no GL** (the greeter draws with the CPU, and the numbers of the two cards are in "Measured on a real card"). If a machine ever needs GL for the greeter, it is a second path with its own audit, not a flag.
- Touch and the on-screen keyboard.

## Prototype of the scanout (2026-12-29)

**Decided by the user (2026-12-29):** the software path lives in `sysdeck-kiosk` and uses the `drm` crate directly. `sysdeck-compositor` is not touched and keeps `sysdeck-wm` as its only consumer. A mode of `sysdeck-window --greeter` with no GPU comes as a second step, after these numbers: without it, taking GL out of the compositor would only move it to the greeter's process.

`crates/sysdeck-kiosk` (a workspace of its own, `unsafe_code = "forbid"`, the lints of `sysdeck-wm`) so far holds only the scanout and a benchmark: `DumbScanout` keeps two dumb buffers, copies the damaged rectangles of a `wl_shm`-like picture into the one that is not shown (the damage of this frame and of the one before, since that buffer is two frames old; more than 16 rectangles become the whole picture) and flips. The wait for the flip is bounded to one second. The pure parts (copy with bounds, the damage history, the report) have 24 tests and no surviving mutant (one equivalent one, `<` against `<=` on a clock, is excluded and said so in `.cargo/mutants.toml`); the card itself is not mutated, it is measured. **The prototype uses the legacy `set_crtc` and `page_flip`, not an atomic commit**: it is a measurement, and the atomic path is built with the kiosk.

**Measured**, AlmaLinux 10 (kernel 6.12) under KVM, the virtual `bochs-drm` card, 75 Hz (a frame is 13.3 ms), 8 seconds each:

| Screen | Scenario | Copy (mean / p99) | CPU of one core |
| --- | --- | --- | --- |
| 1280x800 | cursor of the field blinks (2 a second) | 0.41 ms / 3.3 ms | 0.12 % |
| 1280x800 | a small rectangle at every frame | 0.15 ms / 0.19 ms | 1.9 % |
| 1280x800 | every pixel at every frame | 1.5 ms / 1.9 ms | 12.8 % |
| 3840x2160 | cursor of the field blinks | 2.7 ms / 29.9 ms (the first frame) | 0.74 % |
| 3840x2160 | a small rectangle at every frame | 0.85 ms / 0.91 ms | 10.9 % |
| 3840x2160 | every pixel at every frame | 11.9 ms / 13.2 ms | 50.4 % (37 frames a second, not 75) |

**Against the criterion** (a blinking cursor under 5 % of a core at 4K, a whole change in one frame): the blink passes by far (0.74 %). A whole change at 4K does **not** fit with margin (89 % of a frame to copy, and it did not hold 75 Hz); a login screen does not repaint every pixel at every frame, but it does once when it appears. **What this does not say:** it is a virtual card whose memory is read and written through a window of the machine, not a real one, and it was not measured on a 4K monitor. And the 10.9 % of the moving rectangle is probably not the copy but the mapping: each frame maps the whole 33 MB buffer and unmaps it (the `DumbMapping` borrows the buffer, so it cannot be kept in the struct in safe Rust). **Next measurements:** keep the mapping (one way in safe Rust is to give the two buffers a lifetime of the process), and repeat on the 4K of the laptop and on a real card, before deciding between the dumb path and the GL one.

**`unsafe` of this path:** none of ours. `drm` has 51 and `drm-ffi` 81 (the ioctls and the mapping), and `rustix`, which they stand on, is large (1,670) but only its `poll` and the `ioctl` wrappers are reached. For comparison, the fork has 337, mostly GL calls. They enter the audit of the kiosk's graph in the order above.

**With the mapping kept (2026-12-29, same virtual 4K card, `--keep-mapping`):** the hypothesis above was right. The two buffers are mapped once (the mapping borrows its buffer, so in safe Rust the buffer is leaked and lives as long as the process; the kernel frees it when the kiosk ends, which is why it is a flag of the prototype and not yet how the kiosk will hold its buffers: a screen that is unplugged must give its buffers back).

| 3840x2160 at 75 Hz | Mapped at each frame | Mapping kept |
| --- | --- | --- |
| cursor of the field blinks | 0.74 to 1.7 % of a core | 0.12 % |
| a small rectangle at every frame | 10.8 % (0.83 ms a copy) | 0.87 % (17 us a copy) |
| every pixel at every frame | 49.7 %, 299 frames of 600 (does not hold 75 Hz) | 24.1 %, 599 frames of 600 (2.2 ms a copy, holds 75 Hz) |

So **both parts of the criterion are met in the virtual machine** once the mapping is kept: the blink is far under 5 %, and a whole change fits in a frame with margin. It still says nothing of a real card.

**Plan to measure on real hardware** (before choosing between this path and the GL one):

0. Build it where it will run, from a checkout of `main` (the crate is its own workspace and needs no system library, `drm` is pure Rust): `cd crates/sysdeck-kiosk && devenv shell -- cargo build --release`. The binary is `crates/sysdeck-kiosk/target/release/sysdeck-kiosk`. On NixOS, `programs.sysdeck.kiosk.enable = true` installs the program and `sysdeck-kiosk-measure [/dev/dri/cardN [seconds]]`, which runs the six runs below and saves them in `kiosk-cardN.txt` (`nix/README.md`). Nothing is packaged for deb, rpm or Arch until the numbers say the dumb path stays.
1. A console with no graphical session and no other program holding the card (`systemctl isolate multi-user.target`, or a TTY on a machine that boots to text). Run `sysdeck-kiosk --card /dev/dri/cardN --scenario S --seconds 20 [--keep-mapping]` for the three scenarios, each with and without `--keep-mapping`, and keep the output. All six runs of one card, saved to a file (about six minutes at 20 s each, run from a TTY, as the user who owns the card through `video`/`seat`, or as root):

   ```sh
   for s in blink cursor full; do for k in "" --keep-mapping; do
     echo "== $s $k"; ./sysdeck-kiosk --card /dev/dri/cardN --scenario $s --seconds 20 $k
   done; done 2>&1 | tee kiosk-cardN.txt
   ```
2. The laptop (Intel), with its own panel and then with the 4K monitor: say which card each `cardN` is (`ls -l /dev/dri/by-path`) and the resolution and refresh rate printed. A card that is also driven by a discrete GPU (the RTX 4060 Ti) is measured on its own, with the monitor on that one.
3. What to bring back: the three blocks of output of each combination, and whether the picture was seen (a flat color that changes, no tearing at the top, nothing black). That last is not in the numbers and is the first thing to look at. The output names the card and its driver, lists every connector (`*` marks the one in use) and splits the processor share into `user` (the program's own code) and `system` (the kernel working for it, the page flips); a failure names the step that failed (open the card, read the resources, create a buffer, set the mode, page flip) instead of a bare "Permission denied".
4. Decision: the criterion is the two that were set at the start: the blinking cursor stays under 5 % of one core, and a change of every pixel fits in a frame with the refresh rate held (with the mapping kept). The `cursor` scenario, a rectangle that changes at every refresh, is not a criterion: it measures the kernel's cost of 60 page flips a second (see "Measured on a real card"), and a login screen does not flip that often. If a real card is far slower than the virtual one (writes to the buffer that are not cached), the GL path is measured next on the same machine, so the two are compared where it matters.

## Measured on a real card: Intel Arc (2026-12-29)

The panel of the laptop, `xe` driver, 1920x1200 at 60 Hz (frame 16.7 ms), console with nothing else on the card, 20 s a run. The picture was clean: a flat color that changes and the small rectangle, no tearing, nothing black.

| Scenario | Mapping | Frames | Copy mean (max) | CPU: user + system |
| --- | --- | --- | --- | --- |
| blink | each frame | 40 | 169 µs | 0.00 + 0.20 = 0.20 % |
| blink | kept | 40 | 55 µs | 0.00 + 0.20 = 0.20 % |
| cursor | each frame | 1202 | 120 µs (1.6 ms) | 0.05 + 7.75 = 7.80 % |
| cursor | kept | 1202 | 6 µs (1.6 ms) | 0.00 + 6.80 = 6.80 % |
| full | each frame | 1202 | 2.3 ms (3.2 ms) | 13.3 + 5.1 = 18.4 % |
| full | kept | 1202 | 1.15 ms (1.7 ms) | 7.3 + 4.1 = 11.4 % |

- **Both criteria are met.** The blink costs 0.20 % of a core, and a change of every pixel is copied in 1.7 ms at most, a tenth of a frame, with all 1202 frames shown. The first copy of `blink` (1.4 to 2 ms) is the two whole frames that start every run.
- **The copy is to cached memory.** About 9 MB in 1.15 ms is 8 GB/s: the dumb buffer of `xe` is not write-combined video memory, which was the risk of a real card.
- **The 7 % of `cursor` is the kernel, not the copy.** The program's own code takes 0.05 %; the rest is `system`, about 1.1 to 1.3 ms of kernel for each page flip (`blink` gives the same figure: 2 flips a second, 0.20 %). It does not depend on what was damaged, and any path that presents a frame has to flip once per frame; that the GL path would cost the same was not measured. A login screen changes at a few frames a second when someone types, which at that cost is about 1 % of a core.
- **Not explained:** `system` is lower in `full` (4 to 5 %) than in `cursor` (7 to 8 %) with the same 60 flips a second.
- **Still to measure:** the 4K monitor on this card (the connector list shows it when plugged in), and the RTX 4060 Ti on its own, later. The mapping that is kept is leaked for the life of the process and must be freed on hot-unplug before this is more than a prototype.

## Measured on a card passed through: NVIDIA RTX 4060 Ti (2026-12-29)

The guest `sysdeck-nvidia` (`nix/vm/`, NixOS, the open kernel modules, `nvidia-drm.modeset=1`) has the card by VFIO. The binary was built on the host and run in the guest with the loader of the guest's glibc; nothing else was on the card. The output is `HDMI-A-1` with a made-up EDID, 1920x1080 at 60 Hz (frame 16.7 ms), 20 s a run.

| Scenario | Mapping | Frames | Copy mean (max) | CPU: user + system |
| --- | --- | --- | --- | --- |
| blink | each frame | 40 | 276 µs | 0.00 + 0.10 = 0.10 % |
| blink | kept | 40 | 162 µs | 0.00 + 0.10 = 0.10 % |
| cursor | each frame | 1202 | 78 µs (6.1 ms) | 0.15 + 1.10 = 1.25 % |
| cursor | kept | 1202 | 14 µs (6.1 ms) | 0.15 + 0.75 = 0.90 % |
| full | each frame | 1201 | 12.2 ms (12.5 ms) | 47.7 + 26.9 = 74.6 % |
| full | kept | 1201 | 12.1 ms (12.5 ms) | 73.3 + 0.8 = 74.1 % |

- **The blink and a small rectangle are cheap**, as on the Arc: 0.10 % and about 1 %.
- **A page flip is cheaper here than on `xe`**: `cursor` gives 0.75 to 1.10 % of kernel time for 60 flips a second, about 0.12 to 0.18 ms each, against 1.1 to 1.3 ms on the Arc. So the cost seen on the Arc belongs to its driver, not to the dumb path.
- **A change of every pixel is slow.** 8.3 MB in 12.1 ms is about 0.7 GB/s, a tenth of the Arc. That is the speed of memory that is written without cache (write-combined or uncached); it is what the speed points to, not something that was checked in the driver. At 1080p it still fits in a frame (12.5 ms of 16.7, 74 % of a core), but the copy grows with the pixels: **at 3840x2160 it would be about 49 ms, three frames. That is an extrapolation, not a measurement.**
- **Keeping the mapping does not help here.** It only moves the time from `system` to `user`: the copy takes the same 12 ms, so the cost is the memory and not the mapping.

**What this does not say.** It is a guest with the card by VFIO, so the copy may cost more than on the host (the writes cross the passthrough); that is not known. There was no real monitor, so nothing was seen: no tearing, no color, no check that the picture is right. The numbers of the host, with the monitor and at 4K, are still to be taken.

### Open design decision: the full repaint on NVIDIA

What is cheap on both cards is what a login screen does most (a blink, a few characters, a small rectangle). What is slow on NVIDIA is to write every pixel of a large output, which happens when the screen appears, when the mode changes and if the greeter animates over the whole screen.

1. **Accept it, with the dumb path everywhere.** No GL, no EGL, nothing more to audit. The cost is a visible stutter of about three frames at 4K when the whole screen is repainted. It can be reduced without GL by what the greeter does in its mode with no GPU (the second step): no animation that touches the whole screen, and a first picture that is already whole.
2. **A second path with GL, for NVIDIA or for large outputs only.** Full speed whatever the repaint, at the price of what `kiosk.md` set out to remove: the `unsafe` of GL and EGL to audit, a second renderer to keep and more to package.
3. **Measure before choosing**: the card on the host (no VFIO) with a monitor, at 1080p and at 4K, to see whether the 0.7 GB/s is the card or the guest, and whether the picture is clean. Not tried: wider or non-temporal stores for the copy, which write-combined memory may favor.

The recommendation, until the host numbers exist, is (1): the dumb path with a greeter that never repaints everything, keeping (2) for the day the host confirms that a whole repaint at 4K is too slow to accept. Nothing is built for (2).

## The greeter with no GPU: what is built (2026-12-29)

Decided with the user: the mode with no GPU is a **new client**, not a mode of `sysdeck-window` (winit has no `wl_shm`, and sharing its `wl_surface` with a client of ours would take `unsafe`). It stands on `sysdeck-wayland` and `sysdeck-canvas`, with no winit and no wgpu. In pieces, each its own pull request:

1. `sysdeck-wayland::xdg_shell`: the window (the one role the kiosk offers). Built.
2. `sysdeck-grid`, the cells of a terminal screen with no graphics, taken out of `sysdeck-window`. Built.
3. `sysdeck-softgrid`: that grid drawn with the CPU into the pixels of a surface. **It paints only the rows that changed** (the fingerprint of each row is the grid's) **and tells which, as rectangles**, rows one under another being one. A cursor that moves paints the row it left and the row it came to; a surface of another size is painted whole. This is the answer to the NVIDIA numbers above: a blinking cursor is one row (a few tens of kilobytes), not a screen. The damage is per row, not per cell; if a row of 4K turns out to cost too much it can be cut by cells later. Not there: italic (`Writer` has no italic) and what `sysdeck-window` draws with the GPU that is not text, color or boxes.
4. The client, `sysdeck-softwindow` (binary `sysdeck-softwindow --greeter`): the keys (`keys.rs`), the frames (`frames.rs`, over `Pool::buffer` and `Pool::write` of `sysdeck-wayland`), the program in a PTY, and the loop that joins them, as written below. Built, tested end to end against the compositor of the test of `sysdeck-wayland`, and **seen working inside `cage` in a virtual machine** (see below). The option `programs.sysdeck.login.window = "sysdeck-softwindow"` starts it in place of `sysdeck-window`; off by default, and not run on a real machine.
5. `sysdeck-kiosk` with the closed list of globals, and the greeter started in it. Not built.

### Seen in a virtual machine, under `cage` (2026-12-29)

`nix/tests/login-software.nix` is the whole cycle of `nix/tests/login.nix` (the greeter, PAM, the session, the screen coming back, root refused, the login manager stopped) with the greeter drawn by `sysdeck-softwindow` inside `cage`, with the real sandbox of the greeter unit. It passes, and it reads the screen (OCR). What the pictures show: the monospace font of the system (DejaVu Sans Mono, which the confined greeter does find, so the unit needs no new path), the frame of the box continuous with no gaps between cells, the selection of the list of sessions, and the background all the way to the edges.

What it found: the programs of the login package are built together, so the features of their libraries are one set, and `winit` asks that `libwayland-client` be loaded when the program runs; `sysdeck-softwindow` then does the same without asking, and failed with "the wayland library could not be loaded" until it was given the same `rpath` as `sysdeck-window`. **A build that unites it with `winit` makes it depend on `libwayland-client`;** built alone (`nix/tests/softwindow.nix` does) it does not. If the kiosk is to have no C library on the client side, it needs a package of its own.

What it does **not** show: how it feels on a real card (the virtual card is `virtio-gpu` and `cage` draws with `pixman`), the text at the size of a real screen (18 pixels, fixed), or the compositor of the kiosk, which is step 5. `nix/tests/softwindow.nix` runs the tests of `sysdeck-grid`, `sysdeck-softgrid` and `sysdeck-softwindow` in a build with DejaVu given and `SYSDECK_TESTS_NEED_FONT` set, so the tests that look at the ink of a letter fail, and do not pass having checked nothing, if there is no font.

### The loop of the client (decided and built 2026-12-29)

**What building it changed.** (1) A channel with a bound (`sync_channel`) of `calloop` does not wake the loop when its sender is dropped, only the one with no bound does, so a greeter that ended after the loop had read its last output would have left the window open for ever. The reader thread now sends a message of its own (`Output::Ended`) when the program ends, and a test covers a program that ends after writing. (2) The pixels are `Xrgb8888`: what `SoftGrid` paints leaves the fourth byte alone, and with alpha the window would be transparent. (3) The shadow copy is filled with the background when the size is set and all of the new surface is owed to the compositor, so the strip that the cells do not reach (less than a cell at the right and at the bottom) is the background and not black. (4) `Release` of a buffer needs no code: the loop draws after every turn, and what is owed stays owed until a buffer is free. The text size is fixed (18 pixels) and the scale of the output is not followed yet.

One thread, one `calloop::EventLoop` (as `sysdeck-bar` runs). Its pieces, and why:

- **The connection:** `WaylandSource` puts the queue of Wayland in the loop.
- **The program in the PTY:** `sysdeck-terminal` gives a `Read + Send` that blocks. A reader thread moves what it reads into a bounded `calloop::channel::sync_channel` (32 chunks of 8 KiB, as `sysdeck-window` does), so a greeter that floods its output slows down instead of filling memory. The channel closing means the greeter ended, and the loop returns so that `sysdeck-entryd` starts it again. `Session::write_all` blocks, and it is accepted: a key is a few bytes, and it would only wait if the greeter stopped reading for more than the 4 KiB of the pipe.
- **A key that is held:** a `Timer`, armed with the `repeat_info` of the compositor and cancelled when the key is released or the focus is lost; `Keyboards::repeats` says whether the key repeats.
- **The cursor:** a `Timer` of about 500 ms that blinks it, only while the window is `activated`. A blink dirties one row, which is what the benchmark measured as cheap.
- **At rest** the loop sleeps in `poll`: no output, no blink and no key means no wake.

**Pacing.** Nothing draws for each chunk of output. A `dirty` flag and one `frame` callback in flight: if none is in flight, it draws, commits and asks for the next; if one is, it only sets `dirty` and draws when the callback comes. Chunks are joined and the rate is the refresh of the output.

**`configure`.** `Toplevel` tells it once, already answered. `(0, 0)` keeps the size. A new size gives `SoftGrid::fits` columns and rows, which go to the program (`Session::resize`) and to the screen (`set_size`), and `SoftGrid` paints all by itself because the surface changed. The first `configure` makes the first buffer and the first `commit`. The size is cut to the most a buffer may hold (`MOST_BUFFER` of the pool), so a compositor that asks for a surface of a gigabyte gets a refusal.

**Buffers of `wl_shm`.** Two buffers of one `Pool`: `canvas()` gives a free slot, `submit()` the `Buffer`, and `Release` frees the slot. With none free the frame is skipped and tried again at the next `Release` or `frame`. The care is in the age of the buffers: `SoftGrid` repaints only what changed, and with two buffers each is one frame behind. So `SoftGrid` always draws into a **shadow copy** the client owns (a `Vec<u8>` of the whole surface, about 33 MB at 4K), and into the buffer that is chosen the client copies **the damage of this frame and that of the frame before**; after a resize or a new buffer, all of it. `damage_buffer` is told only this frame's damage, because what is expensive on the card is writing what the compositor takes, not the copy in cached memory. On a resize the old pool and buffers are let go after the new one is attached.

**The keyboard, with no `unsafe`.** Already done by `sysdeck-wayland::seat::keyboard`: the keymap is read with a limit and compiled by `libxkbcommon` through `xkbcommon` without its `wayland` feature (no mapped memory, no `unsafe fn`), and each `KeyEvent` has the `keysym` and the `utf8`. What is missing is a pure module, `keys.rs`: a `Keysym` and the modifiers become a `crossterm` key event and `sysdeck_terminal::host::encode_key` writes the bytes, as `sysdeck-window` does with winit. Printable keys go as their `utf8`; with Ctrl or Alt the keysym is used. Dead keys are what the layout gives. Changing the VT is for `sysdeck-kiosk` and `libseat`, not for this client.

**Tests** over `sysdeck-wayland::testing` (it has `xdg`, `shm`, the seat and `FrameDone`) and a fake `Spawner`: the first `configure` makes a buffer whose damage is the whole surface; one character commits one row; no output commits nothing; two outputs before the `frame` make one commit; with no free buffer nothing is drawn and it is drawn after the `Release`; a key writes its bytes; a `configure` of another size resizes the program with the cells that fit; `close` and the end of the program end the loop.

**Order of the pull requests,** each with mutation at zero missed: 1. `keys.rs`. 2. The frames (shadow copy, age of the buffers, damage). 3. The loop, the binary with the table of `sysdeck-cli` and the tests above. 4. Nix, and an option, dormant, that starts it in place of `sysdeck-window --greeter`.

**Risks.** The confined greeter has to read the fonts of the system (`FontSystem::new()` looks for them): the SELinux domain and the AppArmor profile of the kiosk, when they are redone, must allow it, and the `checkPhase` of Nix needs a minimal font for the tests of `sysdeck-softgrid` that check ink (without one they return early). There is no italic (`Writer` has none) and no scale yet (`set_buffer_scale`, a later step).

## The loop (built 2026-12-29)

`sysdeck-kiosk --serve -- PROGRAM` is the login screen. It ends when the client does: well if the client ended well, with the reason if the client or the server failed.

- **The screen.** The card is opened through the seat and made a `DumbScanout` for each connected output, in a `Wall` (see "Outputs"). The server keeps one presenter for its whole life, a `Shared` that points at a slot: with a scanout in it, what the client draws is shown; with none (the console is another's), nothing is shown and the client goes on drawing.
- **`Disabled`.** The scanout is dropped, libinput is suspended (it closes the devices it was given) and every device that the seat opened is handed back (`Session::release_devices`). Nothing is used from then on, and no key goes to the client. A console may still be asked for.
- **`Enabled`.** The card is opened again, the scanout is made again (a screen that comes back with another size ends the run), libinput is resumed, and the server shows the whole picture (`Kiosk::repaint`). The devices are handed back and opened again, and are not kept across, because logind refuses to give a device that the session still has, and gives a new descriptor (which is also not master) when it resumes one.
- **Keys.** `keys::act` decides: `Ctrl+Alt+F1` to `F12` ask the seat for the console (`Session::switch_to`, 1 to 12 and nothing else), everything else goes to the client while the kiosk has the console. The seat may not do what it is asked, and that is a line on `stderr`, not the end.
- **The client.** `child::spawn` makes a socket pair, clears `CLOEXEC` on the client's end only, sets `WAYLAND_SOCKET` (and removes `WAYLAND_DISPLAY`), and closes its own copy of that end. There is no `pre_exec` and no `fork` of ours. Before it starts, `child::leaks` reads `/proc/self/fdinfo` and **refuses to start the client if any descriptor of the kiosk would cross the `exec`**: the card, the seat and the devices of input are the kiosk's. The descriptor that the kiosk makes with `dup` of what libseat gives is made with `F_DUPFD_CLOEXEC` for that reason (it was a plain `dup` in the seat step, and the client would have inherited the card: found writing this step).
- **What the client may cost** (`kiosk-audit.md`, F2 and F4). After each dispatch the kiosk counts `/proc/self/fd` and ends over 256 (`fds::MOST`); release builds are `panic = "abort"`. `LimitNOFILE=` and `MemoryMax=` are for the unit.
- **Keymap.** The one that `xkbcommon` makes with no names, which reads `XKB_DEFAULT_LAYOUT`, `XKB_DEFAULT_VARIANT` and `XKB_DEFAULT_OPTIONS`, and is `us` with none. The unit says the layout of the machine.
- **Seen in a virtual machine (2026-12-29, `nix/tests/login-kiosk.nix`):** with the logind of NixOS and the virtio card of qemu, the kiosk shows the greeter, the keys reach it, `Ctrl+Alt+F2` and back lets the devices go and takes them again with the same process and no line of error, and the greeter is on the screen again. **Not seen on a real machine:** the real driver, the permissions of `/dev/dri` of that machine, and the master of the card on a real GPU are what the first try on one is for.
- **Waiting for the card (built 2026-12-29).** When the seat says `Enabled` the card is opened again and the wall is made again. After a resume the driver may not be ready (the device is not there yet, or is busy): that is not the end of the login screen. A try that fails lets go of everything it took (the seat does not give a device that it still has) and is tried again at each tick, for up to **ten seconds from the first failure** (`comeback.rs`, `CARD_WAIT` in `serve.rs`); past that the kiosk ends with "the card did not come back" and the supervisor starts it again, which is what ends a screen that is stuck. A `Disabled` while it waits cancels the wait. The decision of when to give up is pure and has tests (with the clock given); the loop that retries is joined in `serve`, which needs a card, so **the retry itself has not been run**: the virtual machine's card does not fail on `Enabled` and nothing here makes it. It is for the first try on a machine that suspends.

## Trying it on a machine

`sysdeck-kiosk --serve` has been run only in a virtual machine (`nix/tests/login-kiosk.nix`). The first try on a real one is **`sysdeck-kiosk-try`** (`tools/kiosk-try.sh`; on NixOS `programs.sysdeck.kiosk.enable = true` installs it with the programs of the configuration, anywhere else `SYSDECK_KIOSK` and `SYSDECK_SOFTWINDOW` say which programs to run). It keeps everything in one folder and one `.tar.gz` to send back.

**How:** from a text console (Ctrl+Alt+F3) that you logged into as yourself, with no graphical session and no `sudo` (the command refuses as root, and with `WAYLAND_DISPLAY` or `DISPLAY` set, unless `--force`): `sysdeck-kiosk-try` (`--card /dev/dri/cardN` if it is not the first card that has a screen; `--seconds N`, 60 by default). The screen is the kiosk's for that time, and the window is a **shell** where the greeter will be (the script puts a `sysdeck-greeter` beside a copy of `sysdeck-softwindow` that does that), so there is something to type into. While it runs, in this order: type in the window; Ctrl+Alt+F2, and Ctrl+Alt+F3 to come back; plug or unplug a monitor if there is one; `systemctl suspend` from another console and wake it (this is the one that is not known, and what "Waiting for the card" is for). It ends by itself; if the screen is stuck, Ctrl+Alt+F2, log in, `pkill -f sysdeck-kiosk-try`.

**What it keeps:** `summary.txt` (what was seen, and `LEAK` or `no leak`), `kiosk.log` (what the kiosk said: a line with `info` is information and one with none is a warning or an error), `samples.txt` (every five seconds: the descriptors of the kiosk and of what it started, their memory and threads, and each screen), `system.txt` (the user, the session of logind, `/dev/dri`, `/dev/input`, the connectors and their modes, the drivers, who else has the card), `client-fds.txt` and `client-fds-samples.txt` (what the greeter held: **it must hold neither the card nor a device of input**, which is S3 on a real machine), `journal.txt` and `journal-relevant.txt`, and `dmesg.txt`. A user who is not in the group of the journal sees only their own lines in it, and not those of logind or the kernel: the summary then says so, and gives the command to run as root to add them.

**Tried in** `nix/tests/kiosk-try.nix`: a user at a text console of a virtual machine types the command, the window is read from the screen and what is typed arrives, the folder has what is promised, nothing held the card or a device of input, and as root or in a graphical session the command refuses. One thing seen there and not understood: when the time is over the script stops the kiosk and `wait` says 127 (a process that is not a child), not the 143 of a signal; it is written in the summary as what `wait` said and means nothing else.
