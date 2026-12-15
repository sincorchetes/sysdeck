# The Wayland protocols of `sysdeck-wm`, and who may use each

**Approved by the user on 2026-12-10**, closing gate 3 of `docs/design/compositor.md`, with the two changes it makes to that file.

## Who a client is

| Level | Who | How it is known |
| --- | --- | --- |
| **Session** | The parts of the desktop: bar, launcher, notifications, locker, portal | The compositor starts them itself and gives each **a socket already connected** (`WAYLAND_SOCKET`). The connection is the identity |
| **Application** | Any program of the user | Connects to the public socket |
| **Sandboxed** | Flatpak and the like | Connects through a socket of `wp-security-context` |

This **changes** what `compositor.md` says (matching the process id of the socket): an id can be reused or inherited, a connection made by the compositor cannot be claimed by another.

**What this does not protect from:** an unsandboxed program of the same user can change files that session programs load, or trace them where the system allows it. The levels keep programs from *asking* for what they should not have; the wall against a hostile program is the sandbox.

A client that asks for a protocol above its level **does not see it announced**; if it binds it anyway, that is a protocol error and a line in the log.

## For every client, sandboxed ones too

| Protocol | What it is for | Limit |
| --- | --- | --- |
| `wl_compositor`, `wl_subcompositor`, `wl_shm`, `xdg-shell` | A window | Surfaces, windows and buffer sizes per client |
| `linux-dmabuf`, `linux-drm-syncobj` | Pictures from the graphics card, with explicit sync | Formats the card really takes |
| `wl_seat`, `wl_output`, `xdg-output`, `cursor-shape` | Keyboard, pointer, monitors | Input only with the focus |
| `wl_data_device`, primary selection | Copy, paste, drag and drop | Only with the focus; sizes bounded |
| `xdg-decoration`, `viewporter`, `fractional-scale`, `single-pixel-buffer`, `alpha-modifier` | How it looks | |
| `presentation-time`, `fifo`, `content-type` | When it is shown | |
| `commit-timing` | When it is to be shown (built 2026-12-15) | |
| `xdg-activation` | Asking for the focus | Only with a token from a real key or click, short lived |
| `idle-inhibit` | A video keeps the screen on | **Only while its window is seen** |
| `text-input` | Writing in other languages | Only with the focus. **Built 2026-12-14** (`src/typing.rs`); `smithay` ties it to the focus of the keyboard |
| `pointer-constraints`, `relative-pointer`, `pointer-gestures`, `tablet` | Games, drawing | Only with the focus; a key of the compositor always frees the pointer |

`idle-inhibit` is a change too: `compositor.md` has it for the session only, which would stop browsers and video players from keeping the screen on.

## Applications, not sandboxed ones

| Protocol | What it allows | Limit |
| --- | --- | --- |
| `ext-idle-notify` | Knowing that the user is away (`sysdeck-sessiond` uses it) | |
| `xdg-foreign` | A dialog of one program over a window of another | |
| `xdg-dialog` | A program says that a window is a dialog, and if it is modal | **Built 2026-12-14** (`compat.rs`, `floating.rs`): a window that says so floats, as one with a parent or a size that cannot change. The modal ones look the same: no distinct presentation. Not tried with a real program |
| `xdg-toplevel-drag` | A window follows the pointer during a drag (the tab of a browser taken out of its window) | **Built 2026-12-14** (`src/toplevel_drag.rs`; `smithay` has none, so it is written here). The window a program attaches floats and goes with the pointer, held where the program says, until the drag ends, dropped or cancelled; it stays where it was let go and has the keyboard. It does not take part in the choice of what is under the pointer, so the program can tell that it is over another window and dock it. Only a window of the program that drags, only while a drag holds the pointer. Not tried with a real program |
| `keyboard-shortcuts-inhibit` | A virtual machine or remote desktop takes every key | **Built 2026-12-14, in a first form** (`src/inhibit.rs`): the keys are given only while the window has the keyboard **and fills its screen**, and the main modifier with Escape always takes them back from it (until it asks again). The keys of the laptop and the change of console still work. **The resize mode of tiled windows ends** when a program has every key (it is a mode of ours that would take them). **Asking the user, program by program, as planned, is not built**: it needs a window of its own. Not tried with a real client |
| `xdg-system-bell` | A program rings the bell | **Built 2026-12-14** (`src/bell.rs`): there is no sound, so the border of its window flashes in the color of warnings for 300 ms |
| `wp-security-context` | A sandbox making its restricted socket | **Built 2026-12-14** (`src/sandbox.rs`): what connects through that socket is a program of the sandbox (`ClientState::sandboxed`); it cannot make a context of its own and it is **not given the clipboard of every program** (`data-control`). `smithay` has no filter for the other protocols of this table (`ext-idle-notify`, `xdg-foreign`, `keyboard-shortcuts-inhibit`), so a sandbox still has them, which is to be looked at. Not tried with Flatpak |
| `ext-data-control`, `wlr-data-control` | **Reading and setting the clipboard at any time**, with no window | Built 2026-12-11. **The selection of the middle button too** (the user's choice, 2026-12-11, for clipboard managers as CopyQ: any program can read what is merely selected) |

**Not offered, and why** (decided 2026-12-14, when asked what was missing): `xdg-toplevel-icon`, because our titles are text and nothing would use the icon.

**The clipboard is open to every program** (the user's choice, 2026-12-11, replacing "the session only"): clipboard managers, the one sysdeck may have later among them, and tools such as `wl-clipboard` work as on KDE, sway or niri. The cost, said when it was chosen: any program of the user can read what is copied, passwords included. When sandboxes get their own socket (`wp-security-context`) they are not given it.

## The session only

| Protocol | What it allows, so why it is closed | Who |
| --- | --- | --- |
| `ext-image-copy-capture` | **Seeing the screen** | The portal, which asks the user (built 2026-12-12: the client with that role only, and no shared memory); the screenshot of the session |
| `ext-session-lock` | Taking the whole screen and input | The locker |
| `layer-shell` | Drawing over every window | Bar, launcher, notifications (built for the bar and the notifications) |
| `ext-foreign-toplevel-list` and a control of windows | Titles of everything open | Bar, portal |
| `virtual-keyboard`, `input-method` | **Typing for the user** | The on-screen keyboard or input method of the session. **Built 2026-12-14** (`src/typing.rs`): only the program `SYSDECK_WM_INPUT_METHOD` names (NixOS: `programs.sysdeck.wm.inputMethod`) is given them, with a connection of its own, started with the session; unset, nothing is started and no program may type for another. Not tried with a real input method |
| output management | Changing the monitors | sysdeck's Display panel, through the compositor's own socket |

## Not offered

| Protocol | Why |
| --- | --- |
| `wlr-screencopy` | Older form of one above. **Cost:** `grim` of today may not work; checked before step 3 |
| `virtual-pointer`, `libei` | Clicking for the user: no use of ours yet |
| `drm-lease` | Virtual reality headsets (built 2026-12-15; see `compositor.md`, "Headsets") |
| Gamma control | Night light would be a feature of the compositor, not a client's |

## Later, each with its own decision

Tearing control (games): `smithay` has no asynchronous page flips and no protocol; both were added on 2026-12-14 (`compositor.md`, "Tearing"). Color management (`wp_color_management_v1`): `smithay` had none; **written in the fork and built 2026-12-14** with what is true of each screen only (`color.md`). A list of workspaces for bars (`ext-workspace`): not in `smithay`, so **written by us and built 2026-12-11**, for the session only (the bar). It is the standard protocol, used instead of the one of our own that `compositor.md` first planned for workspaces; titles of windows are not told yet.

## What exists to build on

Looked for in `smithay` at `18f064c` (2026-12-09): image copy capture, virtual keyboard and pointer, layer shell, session lock, data control and the list of windows are there. **To be written by us:** output management, the control of windows, tearing control, color management. Image copy capture is **not** in release 0.7.0.

## Open

- How the portal, a service of the user's systemd and not a child of the compositor, gets its session socket. Without an answer there is no screen sharing (step 3).
- Which of these `xwayland-satellite` needs: to be read in its source before step 4.
