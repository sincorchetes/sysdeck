# Indicators of the bar

**Proposed 2026-12-15, asked for by the user; nothing is built.** Wi-Fi, VPN, Ethernet, sound, Bluetooth and recording the screen, as icons in the bar of `sysdeck-wm` (`bar.md`), each with a menu, each turned off from Settings. Read `bar.md`, `icon-font.md`, `network.md`, `bluetooth-and-vpn.md`, `audio.md` and `screencast.md` first; the rules in `AGENTS.md` still apply.

## Look

- **The icons are those of the menus**: glyphs of the font "Sysdeck Icons" (`icon-font.md`), drawn by the bar with `sysdeck-canvas` like every other icon. No picture, no emoji, no color of their own. New glyphs (Wi-Fi with levels, a wire, a shield, a speaker with levels and muted, a microphone, Bluetooth, a record dot) are drawn in `tools/icon-font/` at the next free code points and the `.ttf` is committed; the font test fails if one is unused.
- **The colors are roles of the profile** (`sysdeck-look`: `base`, `surface`, `text`, `accent`, `muted`, `good`, `warn`, `bad`), never values. Idle or off: `muted`. On and in use: `text`. A menu entry that is chosen or connected: `accent`. Trouble (no route, VPN down while it is expected, a microphone that is live): `warn`/`bad`. Recording: `bad`, with the time.
- **They follow the profile**: the bar reads the profile again when it changes (`sysdeck_look::Watch`, as the tray does) and redraws icons and menus together, so choosing other colors in Settings changes all of it with no restart. The levels (signal, volume) are shown by the glyph, not by a color alone.
- **Menus** are the menu of the tray (`bar.md`): a `layer-shell` panel with the keyboard while open, a line of the accent around the base color, `Esc` or a press elsewhere closes it, `j`/`k` and arrows choose, `Enter` does it. Words are in `crates/sysdeck-bar/locales` (en-US and es-ES).
- **Levels are bars of terminal characters**, as the notice of volume and brightness (`▕█████░░░▏ 62%`); `h`/`l`, the wheel or `+`/`-` move them by five.

## Where and how

- **Where they sit is chosen in Settings** (decided 2026-12-15, the user's), as the tray's place is: `left` (after the workspaces), `center` or `right` (before the words, the default), in `[bar_indicators] place`. They keep this order among themselves: recording, VPN, Ethernet, Wi-Fi, Bluetooth, sound. The bar follows a change at once. Left click opens the menu; middle click does the quick action (turn Wi-Fi or Bluetooth on or off, mute); the wheel over sound changes the volume. A tooltip says the state in words (as the tray's does).
- **Hidden when there is nothing to show:** no Wi-Fi device, no adapter, no sound server, no Ethernet device, no VPN connection configured.
- **Turned off is not loaded** (decided 2026-12-15, the user's): an indicator that Settings turns off has no source: its thread is not started and its bus connection is not opened, so it costs no memory, no wake-ups and no signals. Turning it on starts it; turning it off stops and drops it. **There is no "hide when idle"** (decided 2026-12-15, the user's): an icon that comes and goes would have to be brought back through Settings, which is more steps; an idle indicator is shown muted and stays where it is.
- **State comes from a crate of its own, `sysdeck-indicators`** (no graphics), on a thread of its own as `sysdeck-mpris` and `sysdeck-tray` are, so a service that hangs only freezes its own icon. Each indicator is a trait (`Source`: `state()`, `actions`, a change channel) with a fake for tests; the bar depends on the traits only.
- **Reuse, do not copy:** the NetworkManager, BlueZ and PipeWire readers of `sysdeck-wifi`, `sysdeck-ethernet`, `sysdeck-vpn`, `sysdeck-bluetooth` and `sysdeck-audio` are moved to the shared crate step by step, and the panels use them from there (one reason to change each).
- **Exception to record when built:** `bar.md` says the bar's process touches no system bus. These indicators need the **system bus** (NetworkManager, BlueZ), unprivileged, the same calls the TUI panels make; privileged changes still go through the polkit of the system, and the password is asked by `sysdeck-polkit`'s window. No capability, no service of ours, nothing for polkit to learn.

## The menus

- **Wi-Fi:** `Wi-Fi: on/off` (`Enter`); the networks in range, strongest first (name, bars of signal, a lock if secured, the connected one marked); `Enter` connects to a known one; a new secured one opens the Wi-Fi window to type the key; *Scan*; *Open settings…*.
- **VPN:** the connections NetworkManager has, with their state; `Enter` brings one up or down; *Open manager…*. The icon is lit while one is up.
- **Ethernet:** the wired devices (name, state, address); `Enter` connects or disconnects; *Open settings…*.
- **Sound:** the outputs, the default marked (`Enter` makes one the default), the level of the default as a bar and *Mute*; when there is a microphone, the inputs, its level, *Mute microphone* and *Noise reduction* (only if the system already offers a node for it; the bar loads no module); *Open settings…*.
- **Bluetooth:** `Bluetooth: on/off`; *Search* (starts and stops discovery, which is also stopped when the menu closes); *Discoverable* (on for a time, 2 minutes, then off); the devices near and paired (name, battery if known, the connected one marked), `Enter` connects or disconnects; pairing a new one opens the Bluetooth window, where the PIN agent is (there is only one agent); *Open settings…*.
- **Recording:** idle, it asks before doing anything: *Screen*, *Area*, *Window* (a list of the windows by title) and, below, the sound (*none*, *desktop*, *microphone*, *both*, as `SYSDECK_WM_RECORD_SOUND`). While recording, the icon is `bad` with the time, and its menu is only *Stop recording*.
- ***Open settings…*** starts `sysdeck-window --panel <id>` (one flag, with the ids of this list only: `wifi`, `vpn`, `ethernet`, `audio`, `bluetooth`), like `--apps`: the panel alone, the whole screen, closing with `Esc`. Started as the user with no shell and a fixed argument list.

## Recording from the bar

The keys and the bar must do the same thing, so the bar does not start the recorder: it **asks the compositor**, as `sysdeck-shot --pick` does, with a file in the folder of the session (`sysdeck_monitors::capture`), say `record-request`, in a closed vocabulary (`screen`, `area`, `window <id>`, plus the sound). The compositor reads it, forgets it, checks it (not behind the lock, one recording at a time, the id is one it listed) and does what the key does. *Area* starts the same drag over a picture of the screen; *Screen* is the screen of the bar that was clicked. Stopping writes the existing `record-stop`. The list of windows is the one `sysdeck-capture` already reads.

## Settings

`config.toml`, `[bar_indicators]`: a boolean for each (`wifi`, `vpn`, `ethernet`, `sound`, `bluetooth`, `record`), all `true` and `place` (`left`, `center`, `right`). A value that is not valid is dropped like any in that file (`config.md`). The Settings panel gets rows for the place (`Enter` goes round, as the tray's) and one for each indicator, beside those of the tray, and the bar follows at once.

## Security

- **Everything the world says is untrusted:** network names, device names, window titles and what a peer calls itself. At most 64 networks and 32 devices are read and 12 rows shown (the rest scrolls); a name is cut at 32 characters, with no control characters or marks that turn text around, as in the tray.
- **Anti-TOCTOU:** *Connect* pins what was shown (the NetworkManager connection UUID or access point and its security, the BlueZ address, the window id). Right before acting, the live state is read again; if it no longer matches (another network under the same name, a device that went away), nothing is done and the list is refreshed.
- **Least privilege:** the bar stays unprivileged and gets no capability; no `unsafe`; no process but the *Open settings…* one is started.
- **A live microphone** is shown with `warn` while any program records it, besides the mute.

## Steps

1. The glyphs and the crate `sysdeck-indicators` with the traits, fakes and the profile roles; icons on the bar, with Settings.
2. Sound (the session bus, nothing privileged), with its bar of levels.
3. Wi-Fi, Ethernet, VPN.
4. Bluetooth.
5. Recording, with `record-request` in the compositor.
6. `--panel <id>` in `sysdeck-window`. Each step: unit, integration with the fakes, mutation and types; no file over 300 lines.

## Decided and open

- **Decided 2026-12-15, the user's:** the place is set in Settings; noise reduction is offered only if the system already has the node (the bar loads no module); a turned-off indicator is not loaded; there is no hide-when-idle; a pairing started from the bar opens the Bluetooth window and the bar never offers the PIN (one agent only).
- **Open:** nothing for now.

## State

- **Built 2026-12-15:** `[bar_indicators]` in `config.toml` (`sysdeck_core::bar_indicators`: `place` and a boolean for each indicator, all on unless turned off) and its rows in Settings (the place goes round with `Enter`, one row per indicator). **Not yet:** the glyphs, `sysdeck-indicators`, anything in the bar; the bar does not read the section yet.
- **Built 2026-12-15, second step:** the glyphs for the speaker muted, the microphone (and off) and the dot of recording in the font (`icons_indicators.py`, 44 icons), and the crate `sysdeck-indicators`: the states of each indicator with their glyph and color role (`Icon`, `Tone`), the trait `Source` with a fake, and `Bank`, which loads a source only for an indicator that is on (the reading is of the sources that exist; none of the real ones yet). The icon does not show a level of signal or volume: the menu does (open).
- **Built 2026-12-15, third step:** the bar draws the indicators (`crates/sysdeck-bar/src/indicators.rs`, `picture/icons.rs`): glyphs of the font in the role colors of the profile, in the place chosen in Settings (a row of their own, or the same row as the tray when both are in one place, after it), and it follows `[bar_indicators]` and the profile as they change. Only **sound** has a real source: the level and mute of the output in use, read from PipeWire like the Audio panel does (`sysdeck_audio::default_output`) on two threads that end when the indicator is turned off or dropped (the one that follows ends at the next event of the server). **Temporary coupling:** `sysdeck-indicators` and so the bar depend on `sysdeck-audio` (and through it on the panel crates) until the sound reader is moved to a crate of its own, as "Reuse, do not copy" says. A click or a tooltip on an indicator does nothing yet; Wi-Fi, Ethernet, VPN, Bluetooth and recording have no source, so they are not shown yet.
- **Built 2026-12-15, fourth step:** the **menu of the sound indicator**. A left click opens it under the icon, as the menu of an app of the tray is shown (the same layer, look and keys; `menu::Owner` says whose it is): the level as a bar of blocks (`Left`/`Right` move it five percent, a slider that `Enter` and a click leave alone), *Mute* or *Unmute*, the same for the microphone in use when there is one, and the outputs with the one in use marked (`Enter` makes one the default). A middle click mutes or unmutes without a menu. The menu is read, and what is chosen is done, on threads of their own (`sysdeck_audio::default_output::menu`); a change **checks again on a reading of its own** that it can be done (the output chosen must still exist, the one in use is the one acted on), and an output is found by what was read when the menu was built (`Open::pins`), never by its place in the list now. At most 12 outputs, names cut at 48 characters with no control characters. **Not yet:** noise reduction, a click for the level by position, *Open settings…* (needs `--panel`), and the menus of the others.
- **Built 2026-12-15, fifth step: Wi-Fi.** The indicator (`sysdeck_wifi::indicator`: the radio and the link of the first Wi-Fi interface, read from NetworkManager like the panel does, through the generic `Watcher` that the sound one now shares) and its menu: *Turn Wi-Fi on/off*, the networks in range (at most 12; name cut at 48 characters, bars of signal, the connected one marked), *Look for networks* and *Disconnect*. **Exception recorded, decided 2026-12-15 with this design:** the process of the bar now opens the **system bus**, unprivileged, for the same calls the Wi-Fi panel makes (NetworkManager asks polkit itself when a call needs it); the part of `bar.md` that says the bar touches no system bus was about the watcher of the tray. **Joining a network:** one with a saved profile or an open one is joined from the menu; a secured one with no profile is listed but not offered (it says it needs a password), because asking for it belongs to the window (`--panel wifi`, not built yet; when it is, those entries are enabled and open it). **Checked again before acting:** the network is looked up again by name and must have the same security and the same profile as the user saw, otherwise nothing is done (a twin under the same name that downgraded to open, a profile that was replaced).
