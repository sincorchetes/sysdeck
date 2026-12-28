# The kiosk compositor of the login screen

Design, **not built**. Decided 2026-12-28 by the user: the login screen stops using `cage` and runs on a compositor of ours. The reasons and the list of what to study are in `docs/design/login.md` ("A kiosk compositor of our own"); this file is the design that follows from them, and the plan for the audit that `unsafe` code in the way requires.

## What it is

One binary, `sysdeck-kiosk`, started by `sysdeck-entryd` in place of `greeter-compositor` + `cage`. It owns the output, takes the input, runs **one** client (`sysdeck-window --greeter`) and ends when that client ends, so that the login manager brings the screen back.

It is **not** `sysdeck-wm` cut down by switches. `sysdeck-wm` carries what a login screen must not offer (a tree of windows, layer shell, screen capture, clipboard, lock, color management, a control socket). A kiosk made by turning those off is a kiosk whose safety is a list of things somebody has to remember to keep off. The kiosk is built the other way: it starts from nothing and a global is added only when the client cannot start without it.

## Where the code lives

- **`sysdeck-kiosk`** (new crate, `unsafe_code = "forbid"`, same clippy lints as `sysdeck-wm`: no `unwrap`, `expect`, `panic`, indexing or unchecked arithmetic). It is a workspace of its own like `sysdeck-wm`, on `sysdeck-compositor` (the fork of smithay).
- **Shared with `sysdeck-wm`** only where the code is small, has no policy and is already tested: the GPU report and the choice of card, the monitors file reader (`sysdeck-monitors`), the descriptor limit. Anything shared moves to its own crate first, in its own PR, so the kiosk does not depend on the whole window manager.
- **Features of the fork** the kiosk asks for, and nothing else: `backend_drm`, `backend_gbm`, `backend_egl`, `backend_libinput`, `backend_udev`, `backend_session_libseat`, `renderer_gl`, `wayland_frontend`. **Not** `backend_winit`, `desktop`, `renderer_multi`, `xwayland`, nor any protocol crate beyond what the globals below need.

## The globals: a closed list

Offered to the one client, written down and checked by a test that connects and lists the registry (so a global added by a change of the fork shows up as a failing test, not as a surprise):

| Global | Why the client needs it |
| --- | --- |
| `wl_compositor`, `wl_subcompositor` | surfaces |
| `xdg_wm_base` | the window of the client, and its dialogs (stacked over it, centered, focus kept) |
| `wl_shm` | buffers when there is no GPU path |
| `wl_seat` | keyboard, pointer, touch |
| `wl_output`, `xdg_output` | the size and scale of the screen |
| `zwp_linux_dmabuf_v1` | buffers of the GPU |
| `wp_viewporter`, `wp_fractional_scale_v1`, `wp_presentation` | scale and timing, only if the client uses them |

Never offered: Xwayland or any X, `wlr-layer-shell`, any capture or screencopy, `wlr-foreign-toplevel`, data-control, primary selection, virtual keyboard, input method, output management, session lock, security-context, any socket or protocol that lets a second program drive the screen. There is **no control socket** and no D-Bus name: the kiosk has no API.

The socket of the client is created by the kiosk and handed to the one client by descriptor (`WAYLAND_SOCKET`), so there is no path in `$XDG_RUNTIME_DIR` for anyone else to connect to.

## Behavior

- **One view.** At most one client; its window fills the output. A second `xdg_toplevel` from it is refused. Popups and dialogs of that client are stacked and centered over it.
- **Life of the client.** When the client exits, or dies, or does not map a window within a bound time, the kiosk ends with a status that `sysdeck-entryd` reads as "start the screen again". A client that keeps dying is `sysdeck-entryd`'s concern (back-off already there), not the kiosk's.
- **Outputs.** Decided here: **the same picture on every connected output, each scaled to its own mode** (no output black, none half a screen). Hot-plug adds or removes an output without restarting the client. The `-m last` behavior of `cage` is not kept. Open: mirror versus "the output with the keyboard or the built-in panel"; mirror is the default until a machine with two screens says otherwise.
- **Keyboard.** The kiosk takes before the client: the change of virtual console (Ctrl+Alt+F1..F12, through libseat) and nothing else. It forwards **no** compositor shortcut, because the kiosk has none. A key that is not for the client is dropped, never acted on.
- **Seat and session.** `libseat` through logind opens the card and the input devices; the kiosk runs as the unprivileged `sysdeck-greeter` user with no capability. The unit keeps `PAMName=sysdeck-greeter`, tty1, and the SELinux and AppArmor domains of `docs/design/mac-policies.md`, **adjusted** when the kiosk exists (no `greeter-compositor`, no Mesa-for-cage rules we cannot explain, no `signal` to `init_t`, no X sockets).
- **Suspend and resume, GPU loss, two cards.** Taken from `sysdeck-wm`, which already has to solve them; the kiosk shows a black screen and keeps running until the card is back, and ends (to be restarted) if it does not come back within a bound time.

## Unsafe code: where it is and what is done about it

Our own code in the kiosk has **none** (`forbid`), as in `sysdeck-wm`. The `unsafe` that exists is in what the kiosk stands on. What was measured (2026-12-29, `sysdeck-compositor` rev `e86ad80`):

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

## Order of work

1. This design, and the audit's graph and scope (no code).
2. The audit of the wayland server side (2.1), which does not depend on the kiosk existing and which `sysdeck-wm` already benefits from.
3. `sysdeck-kiosk` with one output, one client, the closed list of globals, and tests with a Wayland test client (the one `sysdeck-wm` already uses in its tests): the registry lists exactly the table above, a second toplevel is refused, the client's exit ends the kiosk.
4. Several outputs, hot-plug, suspend and resume.
5. The audit of the rest (2.2, 2.3).
6. Try on NixOS, Debian 13 and AlmaLinux 10 (virtual machine with virtio-gpu, then real hardware), re-do the SELinux domain and AppArmor profile for the kiosk, and only then let go of `cage`.

## Open

- Mirror versus one output (above).
- Whether the kiosk uses the GL renderer at all: the greeter is a text screen, and a pixman or software path would remove the whole of `backend/renderer/gles` and EGL from the build and from the audit. It costs the smooth drawing of `sysdeck-window` on a high-resolution panel. To be measured before the renderer is chosen, because it is the biggest single cut of `unsafe` available.
- Touch and the on-screen keyboard.
