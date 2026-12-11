# Window manager (compositor) of our own

Decision record for a tiling window manager in the concept of i3, written by sysdeck. **Started 2026-12-10** (the user's choice, over using niri or sway for the workspace first): step 0 is built and nothing of it is on a screen. Read it before writing any line of it; the rules in `AGENTS.md` still apply.

Decided 2026-12-09, asked for by the user, who set the order of what matters: **security, stability, performance and compatibility**. When two of them pull apart, the first one wins: a feature that cannot be made safe is not built, and a faster path that can crash the session is not taken.

## What it is

A Wayland compositor and window manager in one program (`sysdeck-wm`), the way i3 is for X11 and sway for Wayland:

- **The i3 model:** a tree of containers per workspace; a container is a window or a split, horizontal or vertical; the layouts `splith`, `splitv`, `stacking` and `tabbed`; floating windows; workspaces per monitor; marks, a scratchpad and binding modes; rules that match a window by its application id or title. Everything is done from the keyboard first, and with the mouse for what it is natural for (focus, moving a floating window, resizing a split).
- **It is the third session of the desktop, not a replacement of the others.** The sysdeck desktop session keeps niri, and sway is the second one before this exists (see Gates); `sysdeck-wm` would be offered by the login screen beside them, and **never the only one**, so a bug in it never leaves a machine with no way in.
- **Not goals:** effects and animations beyond what helps to see what moved, plugins or scripting of any kind (they are attack surface), and being a whole desktop: the bar, the launcher, notifications and the screen locker are other programs (sysdeck's own, or the ones the session already uses).

## 1. Security

The compositor sees everything typed, including the password of the screen locker, and everything on screen. It is the most privileged program of the session without being root.

- **Written in Rust, no `unsafe` of ours.** The library it stands on (`smithay`, which is also what niri is built on) has its own `unsafe`, behind its API; that is the dependency's, as the PTY is for the terminal. Before it is added its license and what it does are checked (it is believed to be MIT, which is compatible with GPL-3.0-or-later; this is to be verified, not assumed), and so is every crate it brings.
- **No panics from what comes from outside.** A client, the configuration file and the IPC socket are untrusted. In the crate `unwrap`, `expect`, `panic!`, indexing that may fail and unchecked arithmetic are denied by lint; an error in a client's request disconnects **that client** and never ends the session. Sizes, counts and lengths are bounded **before** anything is allocated: windows and surfaces per client, buffers and their sizes, the size of a clipboard offer, the length of a title, the size of the configuration and of an IPC message.
- **Privileged protocols are not given to every client.** Seeing the screen (`screencopy`, `export-dmabuf`), pressing keys for another program (`virtual-keyboard`, `input-method`), seeing or controlling other windows (`foreign-toplevel-management`), changing the outputs (`output-management`, `gamma-control`) and `layer-shell`, `session-lock` and `idle-inhibit` are only for the clients the session itself started (matched by the process id from the socket, not by what the client says it is), or the ones a portal hands a restricted socket (`wp-security-context`, so a sandboxed application has the protocols of a sandboxed application). A client that asks for one it was not given gets a protocol error, not a silent success. Screen sharing goes through `xdg-desktop-portal` with a question to the user, never as a side door.
- **The screen locker cannot be bypassed.** With `ext-session-lock` the compositor shows nothing but its own blank surface from the moment the lock is requested until the locker says unlock; **if the locker dies, the screen stays locked** (the compositor does not unlock itself), input goes only to the locker, and no screenshot, screen sharing or window switching is possible meanwhile.
- **Input is not shared between clients.** A client gets keys and pointer events only while it has the focus; there are no global grabs for ordinary clients. The shortcuts of the window manager are decided by the compositor before any client sees the key.
- **The clipboard and drag and drop are brokered:** one client's offer is copied to another only when that one has the focus and asks; sizes are bounded; the primary selection can be turned off.
- **X11 applications through `xwayland-satellite`** (as the desktop session already does), not an X server embedded in the compositor: a bug in an X client or in the X server stays out of the compositor. It is said plainly that X11 applications can still read each other's windows and keys, as they always could.
- **Least privilege on the machine:** it runs as the user, in a logind session, and gets the screen and the input devices through `libseat` (logind), so it needs **no setuid and no root**. The configuration is read from the user's own folder only; a change to it is validated whole and the old configuration is kept if the new one is not understood.
- **Everything that matters is audited:** the compositor's own log has what was granted to whom (a privileged protocol, a lock, an unlock) and never keys, titles of windows or the contents of anything.

## 2. Stability

A compositor that stops takes the whole session with it, and the user's unsaved work. So it does less, and what it does is boring.

- **A short list of features, finished, before a long one.** Each protocol added has tests and is tried with real programs before the next.
- **The event loop never blocks:** every read, write and call to another process is non-blocking or on its own thread; a client that does not answer (a hung one) is marked unresponsive and left alone, never waited for.
- **The graphics are allowed to fail without ending the session:** a lost GPU or a failed atomic commit is retried and, if it keeps failing, the compositor falls back to the software renderer (pixman) and says so; a monitor unplugged or plugged in is a normal event; a client buffer that is wrong is that client's error.
- **The configuration can be wrong:** an error is told on screen and in the log, and the last good configuration stays.
- **Tests in layers:** unit tests of the tree of containers (the part with most logic, which has no graphics at all), tests with a headless backend and fake clients for the protocols, fuzzing of the parsers (configuration, IPC) and of the requests of a client, and mutation tests of the tree, as the rest of the project. Real clients (a terminal, a browser, a toolkit of each kind) are tried on a virtual machine before each step is called done.
- **Crash is told, not hidden:** a systemd unit for the session that logs why it ended, so a crash is a report and not a mystery. The session returns to the login screen.

## 3. Performance

The budget is stated first so that it is measured and not felt.

- **Nothing is drawn that did not change:** frames are drawn from damage only, synchronized to the screen's refresh, with direct scanout of a full-screen window when the hardware allows it. **An idle desktop uses no CPU** (no timers that wake it without a reason).
- **Targets to measure on the headless backend and a real GPU, written into a test or a script before they are claimed:** time to draw a frame, delay from a key press to the window changing, memory of the compositor with N windows, and CPU at idle. A change that makes one of them worse needs its reason in the PR.
- **No allocation in the path of a frame** that can be avoided; the tree of containers is small and is walked, not rebuilt.
- **Variable refresh and fractional scaling are options**, off until they are proven on the hardware; the default is the plain path that always works.

### The graphics cards (asked for by the user, 2026-12-10)

Stable, fast and able to grow (monitors, windows, more than one card) on **amdgpu, Intel `xe` and `i915`, and NVIDIA with its proprietary driver and with its open kernel modules**. The order of what matters, at the top of this file, does not change. A card is **supported only once it was measured and used on that hardware**: a virtual machine has none of them, so it says nothing about any.

What that asks of the compositor, each measured before it is claimed: explicit sync (`linux-drm-syncobj-v1`), direct scanout and overlay planes with a fallback when the driver refuses, the cursor on its own plane, dmabuf feedback, a loop of drawing for each monitor that starts as late as it safely can, more than one card (laptops with two), and variable refresh.

## Dependencies: first review (2026-12-10)

- **License:** `smithay` 0.7.0 with the features for DRM, GBM, EGL, libinput, libseat, udev, winit, the desktop helpers, the GLES, pixman and multi-card renderers and the Wayland frontend resolves to crates under MIT, Apache-2.0, ISC, Zlib, BSD, Unlicense and Unicode-3.0 terms (from `cargo metadata`), all compatible with GPL-3.0-or-later. **Still to be reviewed:** what each crate does, and the C libraries it links (libdrm, libgbm, EGL, libinput, libseat, libudev, pixman, xkbcommon).
- **What 0.7.0 has** (looked for in its source, none of it run): explicit sync, direct scanout and planes, variable refresh, a renderer for several cards, `fifo` and `commit-timing`, and a workaround for NVIDIA drivers older than 560.35.03.
- **What was not found in it:** asynchronous page flips (tearing, for games), color management or HDR, and a Vulkan renderer.
- **Open:** 0.7.0 (June 2025) is still the last release. niri and `cosmic-comp`, the compositor of COSMIC, are both built on `smithay` and both pin a newer commit of its repository (read in their `Cargo.toml` on 2026-12-10; `cosmic-comp` declares 0.7.0 and patches it). Whether to use the release or to pin a commit is decided before step 1. `cosmic-comp` is GPL-3.0-only: copying code of it would bind ours to version 3 alone. niri is GPL-3.0-or-later, as we are.

## What others do, and what we take (first reading, 2026-12-10)

The user's idea: a synthesis of Weston, `cosmic-comp`, niri and `smithay`. Read in their sources (weston `98bca6c`, cosmic-comp `e822b9a`, niri `7aa0d0e`, smithay `18f064c`); nothing was built or measured.

- **When a frame is drawn.** Weston starts a fixed time before the screen's refresh (7 ms, configurable). `cosmic-comp` draws each monitor on a thread of its own and starts as late as the time its last submissions took allows; **on NVIDIA it draws at once**, because the driver reports the flip early and there is nothing to measure. niri draws a queued monitor from its main loop with no deliberate delay seen.
- **Planes.** Weston looks for a layout of planes with test commits. Both Rust ones use `smithay`'s `DrmCompositor`; niri leaves overlay planes off by default (its comment: odd performance on the author's system) and `cosmic-comp` skips them with a full-screen window or animations.
- **Weston also has** tearing, color management and timeline tracing, and is MIT licensed.

**The synthesis, as the plan to be proven by measurement:** a thread of drawing for each monitor, fed with a copy of where the windows go and no lock shared with the rest; a start of drawing that adapts to measured times, with a fixed margin when they cannot be trusted; on NVIDIA, try to measure with the fences of explicit sync (a hypothesis, not tried); planes tested before they are used and enabled per hardware once measured; and **the measures come first** (frame time, key press to pixel, CPU at idle), taken the same way on niri, `cosmic-comp` and sway on the same machine. "Faster than them" is claimed only with those numbers.

### First measures (2026-12-10, `crates/sysdeck-wm/measure.sh`)

Nested in a Weston with no screen, 1920×1080, on a GeForce RTX 4060 Ti with NVIDIA's open modules. A baseline to compare changes with, not a claim.

| Load | CPU of one processor | Memory (resident / private) | Composing a frame (median / 99 %) |
| --- | --- | --- | --- |
| 1 terminal, still | 0 % | 79 / 26 MB | too few frames to say |
| 30 terminals, still | 0 % | 91 / 36 MB | 0.84 / 3.1 ms (62 frames, while they opened) |
| an animation at 60 frames a second | 11 to 16 % | 76 / 27 MB | 0.16 / 0.6 ms |

**To look into:** with the animation the compositor uses far more processor than composing explains (0.16 ms of the 16 ms of a frame is 1 %). Not known yet where the rest goes; every frame is redrawn whole and handed over through the host. **Not measured:** the delay from a key to the pixel, anything on a real screen, `amdgpu`, `xe`, and other compositors (sway, tried the same way, never drew a frame).

### The size of things on each screen (asked for by the user, 2026-12-10)

Plugging a laptop into a television must not leave text nobody can read until something is configured. **Not built:** today the scale is 1, there is one screen and the titles have a fixed size.

1. **A monitor or a built-in panel:** a scale from its resolution and physical size.
2. **A television** (very large, or saying it is one): a larger one, because it is read from across a room, where the physical size alone would choose 1. A size a screen declares is not trusted when it cannot be true.
3. **A shortcut makes it larger or smaller at once**, with nothing to open.
4. **What was chosen is remembered for that screen** and used the next time it is connected.
5. **The login screen follows the same rule**, since nothing can be configured there.

It belongs to step 2, where the compositor drives real screens.

### Full screen and the keys of the laptop (built 2026-12-11)

**Full screen:** `Super+F`, or what a program asks for. One per workspace; it covers the bar and has no title or border. It fills the screen while it has the focus, with floating windows (its dialogs) still over it; with the focus on another tiled window the tree is seen again, and coming back fills the screen once more. This differs from i3, where the focus cannot leave.

**The keys typed with Fn** (volume, microphone, brightness of the screen and of the keyboard, play, next, previous, stop) are taken by the compositor with whatever is held, **behind the lock too**, and done by starting `sysdeck --volume`, `--brightness` or `--media` (`audio.md`, `desktop.md`). The level they leave is shown (`notifications.md`). Since 2026-12-11 also the key of the **touchpad**, which the compositor turns off and on itself (libinput, bare screen only, off until pressed again or the session ends), and `F14` for noise cancelling (`audio.md`). **Not handled:** the keys of the projector, the camera and those of a maker's own.

### Colors (built 2026-12-11)

Asked for by the user: the whole desktop wears the **color profile chosen in the settings of sysdeck** (`profile` of `config.toml`): the borders, titles and background of `sysdeck-wm`, the bar, the notifications and the lock screen. The profiles are defined once, in `sysdeck-look`, which the dashboard uses too. The compositor and the bar are told of a saved change by inotify on the folder of the configuration (made if it is not there) and redraw at once; nothing looks now and then. The notifications read it for each one and the lock screen when it starts. **The login screen does not follow it:** nobody has logged in.

### X11 programs (built 2026-12-11)

For games and Steam, as decided above: **`xwayland-satellite`** (MPL-2.0), a program of its own, an ordinary client of ours with no privilege, which the compositor starts with the first display nobody has (`SYSDECK_WM_XWAYLAND`; empty is none; NixOS `programs.sysdeck.wm.xwayland`). Programs started afterwards, and the services of the user, get its `DISPLAY`. Its source was read first: it needs `xdg_wm_base`, `wl_compositor`, `wl_subcompositor`, `wl_shm` and `wp_viewporter`, the last added now. Added for games too: **`relative-pointer`** and **`pointer-constraints`** (lock and confine), only for the surface under the pointer, so a shortcut to another window or workspace gives the pointer back. X11 programs can read each other's windows and keys, as they always could.

**Not verified:** Steam or any game; the locked and confined pointer (no program of the test asks for them); it is not started again if it stops.

### Several screens (decided 2026-12-11)

The user chose that a second screen **extends** the desktop (not mirrors it) and **rescales itself** when it is connected. As in i3: each screen shows one of the ten workspaces, one screen has the keyboard, and unplugging loses nothing. **Part 1 built:** the tree knows screens (`sysdeck-wm-tree`, `desktop/outputs.rs`). **Part 2 built:** the monitors of the one graphics card are driven, plugged and unplugged while running (udev), in a row: the one built into the computer first, so **a TV goes to its right**. Each has its bar; the lock covers all of them and is only said to be done when every one has shown a frame without the windows. The pointer crosses between them and takes the keyboard with it; Super+number goes to the screen that shows that workspace, Super+Shift+number sends the window there, and a floating window can be dragged across. Notifications and the password window open on the screen with the keyboard, and screenshots are of that one. Tried only in a virtual machine (`nix/tests/wm-monitors.nix`). **Set from sysdeck** (built 2026-12-11, asked for by the user): the Display panel turns each monitor on or off, chooses its mode and puts it to the left, right, above or below the others, through files and **with no socket** (`desktop.md`). **Not yet:** mirroring, which comes with the scale, moving the focus across screens with the arrows, and monitors on a second graphics card. Both bars show the same list and mark the workspace with the keyboard, not the one their own screen shows, as i3 would: the compositor offers one group of workspaces, and telling each bar its own is still to be done. A cable was imitated by forcing the connector and asking udev to announce it, since the virtual card does not. **Part 3:** the scale of each screen (see "The size of things on each screen").

## 4. Compatibility

Programs must run as they would under sway or niri, and what they need is listed so none is forgotten.

- **First (an ordinary program does not start without them):** `wl_compositor`, `wl_shm`, `xdg-shell`, `xdg-decoration` (the compositor draws the borders), `wl_seat`, `wl_data_device`, `wl_output`, `viewporter`, `fractional-scale`, `presentation-time`, `linux-dmabuf`, `single-pixel-buffer`, `cursor-shape`.
- **Second (the desktop needs them):** `layer-shell` (bar, launcher, notifications), `ext-session-lock`, `ext-idle-notify` (what `sysdeck-sessiond` already uses), `idle-inhibit`, `xdg-activation`, `foreign-toplevel` (a task list), `xdg-output`, and `xdg-desktop-portal` support for file choosers and screen sharing.
- **Third (when asked for):** `text-input` and `input-method` for writing in other languages, `tablet`, `pointer-constraints` and `relative-pointer` for games, `output-management` for the Display panel (as it speaks the niri socket today, behind its `Compositor` trait).
- **X11 applications** through `xwayland-satellite`; **HiDPI and several monitors** with the scale of each, reusing what the login screen and the Display panel already know.
- **Configuration and IPC:** a file in a format of our own, bounded and with errors that say the line (not a copy of the i3 one: an i3 configuration is a program with `exec` and variables, which is the opposite of what is wanted here). **No command socket** (decided 2026-12-10, replacing the IPC socket first written here): shortcuts, moves and rules are decided inside the compositor from its configuration, and nothing outside sends it commands to run. The bar and the launcher get workspaces and titles through a small Wayland protocol of our own, for the **session** level only (`compositor-protocols.md`), over the connection they already have: the compositor **never waits** for an answer, a slow client gets the last state and not a growing queue, and what can be asked is a few typed requests, never text to interpret. **Open:** how the Display panel, which runs in a terminal, is allowed to change the monitors. Compatibility with i3 of the concept and the keys is a goal; of its IPC, not.

## Gates: what has to be true before it starts

1. The login screen is built and in use (`docs/design/login.md`).
2. ~~sway has been the second session for long enough to know what is really missed from i3 and what is not.~~ Waived by the user on 2026-12-10.

Gates 3 and 4 are still open. Step 0 brings no protocol and no dependency; they are due before step 1.
3. A review of the list of protocols above, each with who may use it and why, is agreed. (Agreed 2026-12-10: `docs/design/compositor-protocols.md`, which wins where it differs from this file.)
4. Every dependency it would bring has its license checked.

## Steps, each its own change, each tried before the next

0. **(built 2026-12-10) The tree** (`sysdeck-wm-tree`): containers, splits, layouts, workspaces, focus and moves, with no graphics, fully unit tested. Ten numbered workspaces, at most 256 windows and 16 containers one inside another; `unwrap`, indexing and unchecked arithmetic are denied by lint. **Floating windows** (2026-12-10) are a pile over the tree of each workspace; the one on top has the focus when the focus is among them. **Not yet:** resizing tiled windows, marks, the scratchpad, workspaces per monitor and going around from one edge to the other with the focus; when a window closes, the focus goes to the one before it in its container, not to the one focused before as in i3.
1. **(first part built 2026-12-10) Nested:** the compositor as a window inside another one (winit backend), with `xdg-shell` clients tiled by the tree. `crates/sysdeck-wm` is **a workspace of its own** with its own lock file, because it pins `smithay` at `18f064c` and the packages built offline must not need it; all its crates have licenses compatible with ours. Built: windows, popups placed, clipboard and drag and drop, borders drawn by the compositor, i3's keys with Alt (the host keeps Super), drawing only when something changed. Tried inside a headless Weston with three `foot` terminals: tiled, and no CPU time in 5 idle seconds; **the keys and the pointer have not been tried**. **`linux-dmabuf`** is offered, with the render device of the card (version 4); a buffer is accepted once the renderer has taken it, and at most 64 wait for that. Tried with `es2gears_wayland` on a GeForce RTX 4060 Ti with NVIDIA's open modules, nested: its buffers were taken and it ran at 60 frames a second. Not tried on `amdgpu` or `xe`, and the old `wl_drm` is not offered. **Explicit sync** (`linux-drm-syncobj`) is announced when the card can tell us that a point is reached. A commit is held until its acquire point is, with at most 64 waiting per program and 512 in all (past that the program is disconnected), and what was held for a program that left is dropped. Tried nested on the same NVIDIA card: `es2gears_wayland` (OpenGL) and `vkcube` (Vulkan) named a point on every commit and kept 60 frames a second and a correct picture. **Limits:** the release point is signalled by `smithay` when the buffer is replaced, not by the fence of our own drawing, so a program could in theory draw over a picture the card is still reading; the number of timelines a program imports has no bound; not tried on `amdgpu` or `xe`. **Lock of the screen** (`ext-session-lock`, 2026-12-10, asked for by the user, for `sysdeck-wm`): Alt+Shift+x starts the locker (`$SYSDECK_WM_LOCKER`, by default `sysdeck-lock`) on a connection of its own, given as its input, and **only that program sees the protocol**. Locked is announced once a frame without the windows has been drawn; from then on only the surface of the locker is drawn and gets the keyboard and the pointer, no shortcut works but the one that starts a locker again, and no menu opens. **If the locker dies the screen stays locked, black**, until a new one takes over. Seen nested with `swaylock`: locked, unlocked, and black after killing it; starting a second one after that has not been tried. **Not yet:** locking on idleness, lid or before sleep (that needs the real session). **Menus** take the keyboard and the pointer while open, only for the focused window; they are moved to stay on the screen, drawn over the title bars, and closed when what is shown or focused changes. The user tried them nested on their desktop with a GTK and a Qt editor, and `vkcube` (Vulkan) was drawn well on the same card. **Floating windows** (2026-12-10, after a GTK "About" was cut off by being tiled): a window with a parent, or with one possible size, floats centred at the size its program chose; GTK 3 only says that size with its first picture, so it is looked at again then. Alt+Shift+Space floats or tiles the focused window, Alt+Space moves the focus between both kinds (a host such as GNOME may keep that one), a floating window is moved by its title or with Alt and the left button and resized with Alt and the right one, and Shift with a direction moves it 10 pixels. Part of its title bar always stays on the screen. Seen nested with a fixed-size GTK dialog; The user then tried them nested on their desktop and found them working. **Not yet:** the rest of the first list of protocols, bounds per client other than on the number of windows, a configuration file, and any measure of speed. **Title bars as in i3** (2026-12-10, after the user tried it): every window has one, stacked and tabbed ones are listed above the one shown, and a click on one gives it the focus. The text is the client's, cut to 256 characters without control characters, drawn with `cosmic-text` and kept while it does not change. The shortcuts and moves were confirmed by the user on their desktop.
2. **(first part built 2026-12-11) On the screen:** with no session to be a window of (`WAYLAND_DISPLAY`, `WAYLAND_SOCKET` and `DISPLAY` unset), `sysdeck-wm` drives the first connected monitor at its preferred mode, through DRM (`DrmCompositor`, so planes are used where the card allows), with `libseat` for the session and `libinput` for keyboard, mouse and touchpad (tapping on). It draws the pointer (the client's, or an arrow of its own), **Super takes the place of Alt** as in i3, and Ctrl+Alt+F1 to F12 change console, which logind only allows with polkit. Setting up OpenGL is `unsafe` in `smithay`, so it is done through its `GpuManager`, which does it inside: no `unsafe` of ours. Tried in a NixOS virtual machine (`nix/tests/wm.nix`, software rendering): windows, typing, mouse, click, another console and back, lock and leaving. **First run on real hardware 2026-12-11:** the user started it from a text console on the laptop (Intel Arc, `xe`) and found it working. Not measured there, and nothing is claimed for `amdgpu`, `i915` or NVIDIA on the bare screen; a hang would leave the console unusable (SSH or the power button). **Entry in the login screen** (2026-12-11, `programs.sysdeck.wm.session.enable`, apart from the command so it does not appear unasked): a login shell starts the compositor on the bare screen with its output in the journal (`sysdeck-wm`), tells the user's services `WAYLAND_DISPLAY`, starts `graphical-session.target` and opens a terminal, and undoes both on leaving. `nix/tests/wm-session.nix` goes through logging in, locking and leaving on a virtual machine with our login screen; not tried from GDM. No bar, launcher, notifications, polkit agent, portals or `sysdeck-sessiond` in it yet. **Not yet:** the size of things on each screen, and a second graphics card.
3. **The session:** `layer-shell`, `ext-session-lock`, idle, activation, the privileged protocols with their rules, portals.
4. **The desktop:** XWayland through the satellite, several monitors, scaling, the protocol of our own for the bar and the launcher, the NixOS and RPM packaging.
5. **Daily use** on one real machine, with niri or sway still installed beside it.

Mistakes found at one step are fixed at that step, never carried to the next.
