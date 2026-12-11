# Bar

Decided 2026-12-11, asked for by the user: the bar of `sysdeck-wm`. Read this before changing it; the rules in `AGENTS.md` still apply.

## The design

- **A program of its own, `sysdeck-bar`**, as `compositor.md` has it: a bug in it does not take the session. It runs as the user, with no privilege.
- **Only the one the compositor starts is a bar.** It gets a connection of its own, which is the only one offered `layer-shell` (drawing over windows) and `ext-workspace` (the workspaces). `SYSDECK_WM_BAR` names another program; empty is no bar.
- **It shows** the workspaces that are shown or have windows, on the left, where a click shows one; and the battery, the day and the time on the right. The battery is UPower's `DisplayDevice`, asked every 20 seconds on a thread of its own; a machine without one shows none.
- **It draws only when something changed**: a workspace, the minute or the charge. The words are in `crates/sysdeck-bar/locales`.
- **It never takes the keyboard**, and behind the lock it is neither drawn nor given input.
- Dependencies: `smithay-client-toolkit` and `wayland-protocols` (MIT), `jiff` (Unlicense or MIT), already in the build.

## State

Built 2026-12-11 and tried in a virtual machine (`nix/tests/wm-session.nix`). **Not yet:** it is not started again if it dies; a fixed size that ignores the scale of the screen; one screen; no title of the window, tray, volume or network; no settings.
