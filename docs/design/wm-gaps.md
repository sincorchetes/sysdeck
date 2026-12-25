# Known gaps of `sysdeck-wm` against the usual complaints about i3, sway and Hyprland

Written 2026-12-13, asked for by the user, after comparing our state with the complaints that users of other compositors repeat (sway, Hyprland, Wayland in general). It is a **working list to be refined**, not a decision: each row says what the other docs record, not what was tried. Where a row says "not known", nobody has looked yet. Update the row, with the date and how it was tried, when something changes; move a gap to its own decision record (`compositor.md`, `desktop.md`, `screencast.md`) once someone starts working on it.

**Status words:** *built* (code exists and is in `main`), *tried in a VM*, *tried on hardware* (which one), *not yet* (the docs say so), *not known* (the docs do not say).

## Hardware actually used

Only two machines have run `sysdeck-wm`: a laptop with Intel Arc (`xe`) and a desktop with a GeForce RTX 4060 Ti (NVIDIA open modules). Nothing is claimed for `amdgpu`, `i915`, or NVIDIA's proprietary driver (`compositor.md`, "The graphics cards"). The nested runs were on the 4060 Ti.

## Better by design than the others

| Complaint | What we have | Where |
| --- | --- | --- |
| Only a compositor: bar, notices, lock, launcher must be assembled | Bar, notifications, lock screen, password window, clipboard keeper, screenshots, recorder, launcher and session menu ship with it | `bar.md`, `notifications.md`, `lock.md`, `screenshots.md`, `desktop.md` |
| Sharing one window is not offered (the wlroots portal gives whole outputs) | Own portal offers screens and windows | `screencast.md` |
| X11 programs start an X server at once | `xwayland-satellite` started when the first X program connects; tried nested 2026-12-13 | `compositor.md`, "X11 programs" |
| Configuration that breaks with updates | Own `config.toml`; a change is validated whole and the last good one is kept | `compositor.md` §2, `config.md` |
| A television leaves unreadable text | Scale chosen from resolution and physical size, a rule for TVs, shortcuts, remembered by connector | `compositor.md`, "The size of things" |
| Plugging a monitor in or out | Udev hotplug, nothing is lost when one goes; tried in a VM only | `compositor.md`, "Several screens" |
| Keys typed with Fn | Handled by the compositor, also while locked | `compositor.md` |

## Same problem as the others

| Gap | Detail | Next step |
| --- | --- | --- |
| **Sharing the screen (works, confirmed by the user on 2026-12-14 on the RTX 4060 Ti machine and the Intel laptop)** | After choosing, the stream never existed: the portal could not map the card's buffer (`reading the buffer: Success (os error 0)`), so Brave said `no target node available` and OBS got a black or cancelled share. **Fix merged 2026-12-13 (#394)**: modifiers are tried one by one, linear first, and only a buffer that was read once is kept. **Tried in a VM with the AMD Radeon 610M passed through (2026-12-14, `nix/vm/`)**: `CreateSession`, `SelectSources` and `Start` on the backend, `Enter` in the chooser, a stream of 3440 by 1440 and the node `sysdeck-screen` in PipeWire, gone when the session closes; no error in the journal. Pictures read by a program were **not** tried there (the guest has no reader of video from PipeWire). The user reports the same failure on Intel `xe`, so it is not NVIDIA alone. | Try on the NVIDIA and Intel machines, and read the pictures with a real browser or OBS; if it still fails, read the journal line `xdg-desktop-portal-sysdeck:` and decide again (see `screencast.md`) |
| Chooser shows a second panel behind it | Seen in Brave (screen and window). Not explained; the log shows two `asking` lines in a row at one point, so a doubled `Start` is one guess. The window drops a second question while one is open without saying so. | Reproduce with the fix in place and look at what the compositor draws behind the layer |
| The chooser lists the portal's own and other windows | A window of the portal itself and the sharing program appear in the list. | Decide what to leave out |
| **A game in a window is slow** | On the Intel Arc laptop a game in **borderless window** ran at 20 to 30 FPS and at **60 to over 100 in full screen** (the user, 2026-12-14). In a window the picture is composited; full screen can go straight to the screen. sway and Hyprland do the same, but 20 to 30 is low for what the card can do. Not measured by us yet; **the instruments were added 2026-12-14** (`compositor.md`, "Measuring a game in a window") | `SYSDECK_WM_TIMINGS=1` already counts scanned out and composited frames: take it on the laptop with the game in a window, and see where the time goes (the drawing, the wait for the card, or the copy of the game's buffer) |
| X11 programs are blurry | "X11 programs are stretched" at a fractional scale, as in sway. | Measured 2026-12-25 (satellite 0.8.3, source and a real TV at 1.75 beside a screen at 1): **it cannot**; it gives all X programs the smallest scale of the outputs, so on mixed screens they are small on the sharper one. By the code, the same scale on every screen would avoid it (not tried; `compositor.md`, "X11 programs") |
| A crash loses the session | As any Wayland compositor. The session returns to the login screen (on purpose: a restart would open a locked screen). **Since 2026-12-14** a panic leaves its place and path in the journal, and a compositor that hangs for 30 s is ended and leaves a core file (`compositor.md`, "Crashes and hangs") | Nothing to do beyond keeping the compositor boring |
| NVIDIA on the bare screen | Measured nested only. | Run on the bare screen on the 4060 Ti and write what was seen |
| Other cards | No `amdgpu`, `i915`, proprietary NVIDIA. | A person with that card runs `sysdeck-wm --gpu-report` (`compositor.md`, "Checking a card") and sends it; then try the compositor on it |

## Not built

| Gap | What the docs say |
| --- | --- |
| Mirroring of screens | Built 2026-12-15, also for screens of another size (scaled to fit, with bars); not tried on real monitors (`desktop.md`) |
| Second graphics card | Built 2026-12-15 behind `SYSDECK_WM_CARDS=all` (`compositor.md`, "More than one card"); tried with two virtual cards only; buffers cross through a `MultiRenderer`, never measured between two makes |
| Moving the focus across screens with the arrows | Built 2026-12-15 (`compositor.md`, "Several screens"): `Alt`+arrow past the edge of a workspace goes to the screen that lies that way and `Alt+Shift`+arrow takes the window along; mirrors are skipped. The choice (`crossing.rs`, `neighbor.rs`) is tested against the tree since 2026-12-23; the pointer warp that follows is not. **Tried in a VM only, not on two real monitors** |
| A bar that shows the workspace of its own screen | Built 2026-12-15 (`compositor.md`, "Several screens"); tried in the VM only |
| Input methods (Chinese, Japanese, Korean) | **Built 2026-12-14, not tried with a real one** (`compositor-protocols.md`): `text-input` for every program, `input-method` and `virtual-keyboard` only for `SYSDECK_WM_INPUT_METHOD`. Its window of candidates is a popup of the window that has the keyboard. For X11 programs the input method has to reach them by its own means (`XMODIFIERS`, GTK or Qt modules): the satellite does not carry it |
| `Screenshot` portal | Built 2026-12-15 (`screencast.md`, "The Screenshot portal"); `PickColor` is not offered |
| Marks, scratchpad | **Built 2026-12-14** (`compositor.md`, "Marks and scratchpad"), not tried by the user yet. **Resizing tiled windows is built** (2026-12-14: by their edges with the pointer, with the keyboard, and in a resize mode; `compositor.md`), not tried by the user yet |
| The bar says that a recording is paused | Built 2026-12-15 ("⏸ Recording paused", from the `record-pause` file; `screencast.md`, "Pausing"). Pausing, the folder and quality, and a window as the source of a recording are built (2026-12-13) |
| Screens that appear after the portal started | "Not yet" in the chooser; not listed |
| Rotation of a monitor | Built 2026-12-15 (`desktop.md`); the touch of a panel is turned with it (built 2026-12-15, `compositor.md`, "Touch screens"); drawing tablets are not |
| Tearing | **Built 2026-12-14, not tried in a game yet** (`compositor.md`, "Tearing"): `wp-tearing-control` and `SYSDECK_WM_TEARING`, with a change of our own in a fork of `smithay` |
| HDR, color management | Not in `smithay` 0.7.0 (`compositor.md`); variable refresh is an option, off until proven |
| `commit-timing` | Built 2026-12-15 (`compositor.md`, "Timing"); not tried with a program that uses it |
| Keys of the projector, the camera and a maker's own | The projector (`XF86Display`, or `Alt+O`) goes round the ways of using the screens, the screen saver locks and sleep or suspend open the session menu (built 2026-12-15, `compositor.md`). The camera key is hardware's. **The keys that start a program** (calculator, files, mail, home page) are built (2026-12-23, `compositor.md`) and tested with no keyboard; **not tried on a real one**. **The radios** (WLAN, Bluetooth, `XF86RFKill`) are built too (2026-12-23, over D-Bus, with the airplane mode decided in a pure function); not tried with a real radio or a hardware switch |
| Drawing tablets | Built 2026-12-15 (`compositor.md`, "Drawing tablets"): the tools reach the programs that ask for tablets; the pen is not turned into a mouse for the others, there are no pads and the cursor of a tool is not drawn |

## Not known

Nobody has looked, or the docs say nothing. Each deserves a test and a line here.

- Drag and drop between X11 and Wayland programs: **a file dragged from Nautilus (Wayland) onto DataGrip (X11, through the satellite) opened (2026-12-14, the user, desktop with the RTX 4060 Ti)**. Other kinds of content, and the other way round, not tried.
- Copy and paste between X11 and Wayland programs with complex content.
- Java and JetBrains programs (menus, dialogs): **DataGrip runs and draws sharp on the RTX 4060 Ti (2026-12-14, the user)**. Its license window (a plain top-level with no parent and no fixed size) is tiled beside the main window, as it would be in sway or Hyprland without a rule; the window rule `title=DataGrip float` (its title is only that) floats it (built, not tried yet).
- Steam and games: **opened and played on the Intel Arc laptop (2026-12-25, the user), with and without the confined satellite**; the Steam client keeps the smallest scale of the screens (above). A locked or confined pointer: not verified (`compositor.md`).
- Electron and Chromium alt-tab and focus behavior.
- Position of windows when a monitor is unplugged and plugged again.
- Suspend and wake with an external monitor; battery use while suspended (`sysdeck-sessiond` locks before sleep, but no one has measured a wake).
- Fallback to the software renderer when the GPU is lost: a plan in `compositor.md` §2, not recorded as built.
- Window rules: **built 2026-12-14** (`compositor.md`, "Rules of windows"), not tried in the session yet.

## By design, not a gap

- **No command socket and no scripting or plugins** (`compositor.md` §4): outside programs cannot drive the compositor. Smaller attack surface, at the price of no external automation or global shortcuts from other programs.

## Test debt

- **`SelectionHandler::new_selection` is not observed** (`handlers/selection.rs`). The decision (`refuses_primary`) has a full table of tests, but the call to `clear_primary_selection` that follows it is only seen by a Wayland client that offers a primary selection while `primary-selection off` is set, so mutation leaves `new_selection -> ()` alive. It was alive in `handlers.rs` before the handlers were split. To close it: a test with the `State` of the other handler tests and a client with a primary-selection source.

## How to use this list

1. Pick a row, try it on the real machine, and write the date, the hardware and the result in the row.
2. A row that needs a decision gets its own paragraph in the file of its area and a link from here.
3. Delete a row when it is built and tried on hardware; keep the result in the area's file, not here.
