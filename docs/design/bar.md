# Bar

Decided 2026-12-11, asked for by the user: the bar of `sysdeck-wm`. Read this before changing it; the rules in `AGENTS.md` still apply.

## The design

- **A program of its own, `sysdeck-bar`**, as `compositor.md` has it: a bug in it does not take the session. It runs as the user, with no privilege.
- **Only the one the compositor starts is a bar.** It gets a connection of its own, which is the only one offered `layer-shell` (drawing over windows) and `ext-workspace` (the workspaces). `SYSDECK_WM_BAR` names another program; empty is no bar.
- **It shows** the workspaces that are shown or have windows, on the left, where a click shows one; and the battery, the day and the time on the right. The battery is UPower's `DisplayDevice`, asked every 20 seconds on a thread of its own; a machine without one shows none.
- **What is playing** (built 2026-12-12): `♪ Song — Artists` of the player that started playing last, between the workspaces and the words on the right, in the muted color; nothing while none plays, and left out where there is no room (less than 60 pixels). The players are those of the session bus (MPRIS), followed by the crate `sysdeck-mpris` on a thread of its own, also used by the notifications. What a player says is untrusted: one line, no control characters or marks that turn text around, at most 120 characters; at most 16 players are kept. It is not clickable yet.
- **That the screen is being seen** (built 2026-12-12): `● Screen seen`, in the color of what is wrong, right before the words on the right and before what is playing, for as long as a program has a session of capture open (the portal, a recorder). The compositor says how many are open in the file `capture` of the folder of its session (`sysdeck_monitors::capture`); the bar watches that folder and reads it when it changes, so nothing is polled. It is never left out for lack of room, only cut. It says that a program **can** see, not that it is looking at this moment.
- **It draws only when something changed**: a workspace, the minute, the charge or the song. The words are in `crates/sysdeck-bar/locales`.
- **It never takes the keyboard**, and behind the lock it is neither drawn nor given input.
- Dependencies: `smithay-client-toolkit` and `wayland-protocols` (MIT), `jiff` (Unlicense or MIT), already in the build.

## State

Built 2026-12-11 and tried in a virtual machine (`nix/tests/wm-session.nix`). It has a strip on each screen and follows the scale. **Not yet:** it is not started again if it dies; a click on what is playing to pause it; a bar that marks the workspace of its own screen; no title of the window, tray, volume or network; no settings.
