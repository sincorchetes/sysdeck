# Checks of `sysdeck-wm` on real hardware

Written 2026-12-15, for the day the user tries what was built on 2026-12-14 and 2026-12-15, which has been tried in virtual machines and unit tests only (`roadmap.md`, "Backlog of the window manager"). Each check says what to do, what should happen and what to bring back. **On the bare screen the main modifier is Super** (the shortcuts are written for Alt; `state.rs`, `as_shortcut`).

Before anything: `nix flake update sysdeck`, rebuild, log out and in. To read what the compositor says: `journalctl -t sysdeck-wm -b`. If something fails, bring that and what was on the screen.

## 1. Once, on each machine

- **Which build:** `sysdeck-wm --version` and `sysdeck --version`. The commit in brackets must be the one of `git log -1 --format=%h origin/main` (and `sysdeck-compositor` the `rev` of `crates/sysdeck-wm/Cargo.toml`, 8 digits). `unknown` means `programs.sysdeck.revision = inputs.sysdeck.rev;` is not set in the configuration (`cli.md`).
- `sysdeck-wm --gpu-report`: all lines should be `ok`. On the Intel laptop it has never been run (`compositor.md`, "Checking a card"). Bring the output of a `warn` or `MISSING`.
- Log in: the bar, a terminal with `Super+Return`, and `wayland-info | grep -E 'color|commit|tablet|lease|fifo'` lists `wp_color_manager_v1`, `wp_commit_timing_manager_v1`, `zwp_tablet_manager_v2`, `wp_drm_lease_device_v1` and `wp_fifo_manager_v1`.

## 2. With one monitor

- **Marks:** `Super+M` then `a` marks the window; open another; `Super+'` then `a` goes back to the first.
- **Scratchpad:** `Super+Shift+-` puts a window away; `Super+-` brings it back, floating; again puts it away.
- **Projector key / `Super+O`:** with one monitor nothing happens (and nothing breaks).
- **Recording paused:** `Ctrl+Print` starts a recording, `Ctrl+Pause` pauses: the bar says "Recording paused" instead of "Screen seen"; the same key goes on; `Ctrl+Print` stops. If it fails, the notification now says what `ffmpeg` said: bring it.
- **Screenshot portal:** from a program that asks for a screenshot through the portal (Firefox or Chromium "take a screenshot" of a site that asks, a GNOME program, `gdbus call --session --dest org.freedesktop.portal.Desktop --object-path /org/freedesktop/portal/desktop --method org.freedesktop.portal.Screenshot.Screenshot "" "{}"`): the window asks which screen, Enter takes it, and the answer is a file in `~/Pictures/Screenshots` (`Capturas` in Spanish).

## 3. With two monitors (the Dell and the laptop or a television)

Each of these is also done from the Display panel of sysdeck.

- **Beside each other:** each screen has its own bar, and the bar of each marks the workspace **its own screen** shows (`Super+2` on one: only that bar changes). A click on a bar changes that screen.
- **Focus across screens:** `Super+Left` and `Super+Right` past the last window go to the other screen and the pointer goes to its middle. `Super+Shift+Right` at the edge sends the window over, and the keyboard goes with it.
- **Rotation:** Display panel, "Rotation": 90, 180, 270 on the second screen. The windows, the bar and the pointer must agree with what is seen. Bring a photo if the pointer goes where it should not.
- **Mirror:** Display panel, "Place: Same as the first" on the second. Same size or not: the second shows what the first shows, scaled and centered, with bars if the shape differs, and no bar of its own. The pointer never goes to it.
- **The projector key:** `XF86Display` (or `Super+O`) goes beside, same, only the others, only the first, and beside again. With only the first, the second goes dark and comes back. If it is the first that goes dark, the second must be on.
- **Hot plug:** pull a cable and put it back: the windows of that screen stay in their workspace.
- **The keys that start a program:** with a keyboard that has them, `XF86Calculator` opens the calculator in a small floating window and `XF86Explorer` the Files panel; `XF86Mail` and `XF86HomePage` start the mail program and the browser that Settings, MIME types say (with none chosen, the first that says it opens the type). Press them with the screen locked: nothing must start. Put `bind XF86Mail exec foot` in `wm.conf`: the key starts `foot`; `unbind XF86Mail`: it starts nothing. Bring the journal line (`sysdeck:`) if a key does nothing.
- **The keys of the radios:** `XF86WLAN` and `XF86Bluetooth` each switch their radio and a notice says "Wi-Fi off", "Bluetooth on"; the panels (and the indicators of the bar) must agree. `XF86RFKill` with both on turns both off and says "Airplane mode on"; with one on, both off; with both off, both on ("Airplane mode off"). With a **hardware switch** off, the notice must say the radio is still off. They must work with the screen locked. A laptop with no airplane key: `sysdeck --radio airplane` from a terminal does the same (found 2026-12-24: powering the adapter off leaves `hci0` blocked in `rfkill list`, and BlueZ refuses to power it on again with "Blocked through rfkill"; now the block by software is lifted through `/dev/rfkill` before powering on, and "Busy" is asked again up to three times; a block by hardware is still said as it is). Try with the Bluetooth service stopped (`systemctl stop bluetooth`): the Wi-Fi key still works and the airplane key only touches Wi-Fi. Bring the `sysdeck:` journal line if one does nothing.

## 4. Color

- **Gamut matrix on the Dell** (Standard mode): start the session with `SYSDECK_WM_GAMUT=1` (`environment.sessionVariables.SYSDECK_WM_GAMUT = "1";`). With the monitor in Standard, a photo with strong reds and greens should look neither washed nor over-saturated. Bring a photo of both ways (with and without) or say which is right. If it is right, it becomes the default.
- **Night light and profiles:** they still work with the matrix on (the table of gamma is still given).

## 5. A game and X11 text

- **A game in a window:** start with `SYSDECK_WM_TIMINGS=1 SYSDECK_WM_SECONDS=60`, play 60 seconds with the keyboard on the window, and read the end of the journal (`compositor.md`, "Measuring a game in a window": `commits`, `handed` and the word per frame). Bring those lines. On the Intel laptop the game ran at 20 to 30 FPS in a window and 60 or more in full screen.
- **Tearing:** `SYSDECK_WM_TEARING="steam_app_*"` (or the name of the game), full screen: look in the journal for `the screen refused a page flip that may tear`. If it is not there, ask whether it tears in a test pattern.
- **X11 text:** at 125% or 150% scale, open an X11 program (it starts `xwayland-satellite`): is the text blurry? Bring a photo and the scale. Then the same at 100%: if it is sharp there, it is the scale.
- **X11 confined:** set `programs.sysdeck.wm.xwayland.confine.enable = true;`, log in again, open an X11 program that draws with the card (`glxgears`, then a game or Steam): does it open and run as before? In the journal (`journalctl -t sysdeck-wm -b`) look for `sysdeck-xwayland-confine: it can write only in its own folder…` and for any `Permission denied` of Xwayland. Bring the lines. If a driver needs another folder (`~/.nv`, `~/.cache/nvidia`) or device, the error names it: add it to `extraFolders` or `extraDevices`, and bring the path too.

## 6. Touch, touchpad and tablet

- **Touch screen:** `libinput list-devices` shows it with the touch capability; `udevadm info -q property -n /dev/input/eventN | grep WL_OUTPUT` says the screen it belongs to (nothing if the rules of udev do not set it: then it is the built-in one). Touches go to the window under the finger; the keyboard goes to the window touched. With the screen rotated, the touch must follow: this has never been seen. Bring which way it was off.
- **Three fingers on the touchpad:** a swipe to the left shows the next workspace and to the right the previous one, if it goes far enough and straight; a program must not see it. If it never fires or fires with two fingers, bring `libinput debug-events` of the swipe. **In `wm.conf`** (2026-12-24): `gesture 3 up scratchpad` and `gesture 4 left next-workspace`: each swipe does what it says; `ungesture 3 left` and the swipe goes to the program; `gesture off` and none is the compositor's; `gesture trigger threshold` and it is done as soon as it has gone far enough, with the fingers still down (does it feel better than at release? are two done by one long swipe? it must not be), and bring what you chose. A mistake in a line is told in the journal with its number and the file of before stays.
- **Drawing tablet:** a program that asks for tablets (Krita, GIMP, Xournal++) gets pressure and tilt; in programs that do not ask, **the pen does nothing** (known: it is not turned into a mouse). Bring what the tablet is and what the program did.

## 7. Things that need something we may not have

- **`commit-timing`:** needs a program that uses it (a recent video player or a compositor client that sets a time); if none, skip.
- **Headset (`drm-lease`):** needs a headset (Monado, SteamVR); if none, skip. With one, bring whether the connector was offered (`journalctl -t sysdeck-wm`) and whether the program took it.
- **Two graphics cards:** on a machine that has two (`ls /dev/dri`): start with `SYSDECK_WM_CARDS=all`; both cards' monitors should be screens, the second's called `card1-` and its kernel name (`DP-2`...). Programs' buffers cross through a `MultiRenderer` that copies from the first card: say whether programs show on the second card and how smooth it is (a game, a video). Without the variable nothing changes.
- **HDR** (needs a monitor that says PQ and BT.2020, the TV on the Intel laptop): on NixOS set `programs.sysdeck.wm.hdr.enable = true;` (it puts `SYSDECK_WM_HDR=1` in the wrapper of `sysdeck-wm`; the session is `sysdeck-wm`, "sysdeck window manager" in the login screen) or, from a terminal, start `SYSDECK_WM_HDR=1 sysdeck-wm`. `journalctl -t sysdeck-wm -b | grep -i hdr` is **empty when it works** and says one line, once, when it does not (`the card gave no framebuffer of ten bits`, `max bpc 10 was refused: ...`, `the HDR colorspace was refused: ...`, `the modeset failed`): bring that line. From another terminal, `drm_info` (or `modetest -c`) should show on the TV's connector `Colorspace: BT2020_RGB`, `max bpc: 10` and a non-zero `HDR_OUTPUT_METADATA`. A program that asks (`wp_color_management_v1`) is told BT.2020 with PQ. To look at: that the screen does not go black or change at start, that SDR windows are not washed out or too dark, and that the cursor is wrong (known: it is not converted yet). Without `SYSDECK_WM_HDR=1` nothing must change. **Since 2026-12-24 a monitor that gives no luminance in its EDID (the Samsung TV) is sent a metadata with the four luminance fields at 0, no longer 400 cd/m²**: with `drm_info`, `HDR_OUTPUT_METADATA` must still be there (PQ and BT.2020) with the luminances at 0; look whether the TV still asks for a restart when the mode changes, whether it shows HDR (its own indicator) and whether the picture is as bright as before or dimmer, and bring it either way. Without the log: `sysdeck-wm --hdr-status` says `HDMI-A-1: HDR10 (PQ, BT.2020, ten bits)` and `eDP-1: SDR` (exit code 1 if HDR was not asked for, 2 with no session), and the Display panel (Monitors) adds `HDR` to the row of the TV.
- **Input methods** (`SYSDECK_WM_INPUT_METHOD`): only if a real one (fcitx5, ibus) is used.

## 8. The clients on `sysdeck-client-toolkit`, and the hardened services (written 2026-12-26)

Everything here was built and tested in unit tests, virtual machines and mutation runs, and **none of it has been in a real session**. The Wayland clients stand on `sysdeck-client-toolkit` (pin `e4e6669c`, see `AGENTS.md`); six protocols were moved into it, one pull request each. Do the blocks in this order, in **one session**, and write down which block failed first: it is the one to look at.

- **0. The build:** `sysdeck-wm --version` as in section 1, and `grep -A1 'name = "sysdeck-client-toolkit"' Cargo.lock` of the commit built says `rev=e4e6669c…`.
- **1. Clipboard (`data_control`, #396):** copy text in one program and paste it in another; copy an image; the list of the clipboard shows both. A copy that the password manager marks (`x-kde-passwordManagerHint`) is not kept. Select text only (the primary selection): nothing new in the list. `journalctl --user -u sysdeck-clipboardd -b` has no error. No test covers the handlers of the selection (6 mutants of `watch.rs` missed, `clipboard.md`), so this block is the only check there is.
- **2. Bar (`workspace`, #397):** the workspaces are shown, one is marked, a click on another changes it (the bar sends `activate` and `commit`); open and close a workspace; with two screens each bar marks its own. A click that does nothing: look at `manager` in `screen.rs`, the state of the toolkit must be alive.
- **3. Sharing and recording (`image_copy_capture`, #398; `foreign_toplevel_list`, #402; `linux-dmabuf`, #403):**
  - **A screen:** share it from the portal (the screenshot portal of section 2 does) and record 10 seconds with `Ctrl+Print`; change the scale or the mode of the screen while recording: the capturer must open again and go on (`Next::Resized`), not stop.
  - **A window:** the window list of the portal shows the windows with their titles; share one; close it while it is listed. **`_toplevels` is what this checks:** open a new window while the portal window is up, and it must appear in the list. If the list stays as it was when the portal started, the state of the list was dropped and sent `stop` (`Capturer::_toplevels`, `lib.rs`).
  - **`linux-dmabuf` version 5:** the toolkit binds up to 5; the capturer bound up to 4 before. If a capture or a recording fails on the Intel Arc card with a protocol error, `journalctl -t sysdeck-wm -b` says it: look first at the version bound (`wayland-info | grep -A2 linux_dmabuf`) and at `create_params` and `create_immed` in `crates/sysdeck-capture/src/feed.rs`. A compositor with version 3 only lists the modifiers by event, kept up to 4096 (`dmabuf/modifiers.rs` of the toolkit).
- **4. Idleness (`idle_notify`, #401):** with a short plan of idleness (`power.md`, "Lid, idle and low battery"), leave the machine alone: the screen dims, then locks; moving the mouse after the dim undoes it; **a video playing holds it off** (`idle-inhibit`). `journalctl --user -u sysdeck-sessiond -b` has no error.
- **5. The other clients, which the toolkit also changed under them:** a keyboard now goes through the lock that the fork's #8 put round the objects of xkbcommon, and the pools of memory of the drawing through its #6. Type in the lock screen (a wrong password, then the right one), use the keys in the menu of an icon of the tray, answer a polkit or keyring window, take a screenshot and look at a notification. A client that stops drawing or typing, or dies, is this block.
- **6. The hardened services (#351, #388, #390, #393):** `systemd-analyze --user security sysdeck-clipboardd.service`, and the same for `sysdeck-printingd`, `sysdeck-keyringd` and `sysdeck-backup-watch`: **3.1** each, as measured offline in `nix/tests/units-security.nix` (here it may differ a little; bring it if it is far). The probes (`sysdeck-owners-*@.service`, 5.6 there) are templates of a unit started for each connection: if `systemd-analyze` refuses a template, skip it, the number of the virtual machine stands.
  - **The journal of the probes (#385):** `journalctl --user -b | grep -i owners`: a refused caller says its pid and the cause. Bring any line that says `could not be told` for a program that should be accepted.
  - **A client that is not dumpable (`PR_SET_DUMPABLE` 0):** the probes read `/proc/<pid>/exe`, which a non-dumpable process hides from other users' tools; use the keyring from such a client and see that it is still told. Not tried with the new probes.
  - **`sysdeck-printingd`** with a physical printer, if there is one: it lists it, a test page prints, a job is cancelled from the jobs box. Not tried with a printer.
  - **`%S/sysdeck` shared** by the keyring and the backup watcher: use both in one session (open the keyring, let `sysdeck-backup-watch` make its first check): neither says `Permission denied` in its journal. Not tried together.
  - **`Restart=on-failure` of `sysdeck-clipboardd` (#386):** not tried, and no safe way is known to make the service lose the compositor with the session still up (killing the compositor ends the session, which was tried on 2026-12-25). If it happens by itself, `systemctl --user status sysdeck-clipboardd` must show it started again.

## Tried on the Intel Arc laptop with the Samsung TV (2026-12-25, the user)

- `--gpu-report` (driver `xe`, kernel 7.3): every check `ok`; the only `warn` is the laptop panel, which says no curve of HDR. The five protocols of `wayland-info` are there.
- **HDR:** the TV is driven as HDR10 (PQ, BT.2020, ten bits) and goes back to SDR when it is turned off (`--hdr-status`, #167).
- **Brightness keys** work with and without the TV connected (they did not the time before).
- **Clipboard:** copying, pasting and images work; the journal of `sysdeck-clipboardd` and its probe has no refusal (every caller is told). The compositor was killed: the login screen came back and the next session started the service with no error. A service that loses the compositor with the session still up (`Restart=on-failure`) is not tried.
- **X11 and Steam,** with the confined satellite and without it: they open and run, games included. Steam, small on the TV, is at the scale of the smallest screen (`compositor.md`, "X11 programs").
- `--version` says `unknown` while `programs.sysdeck.revision` is not set (`cli.md`).

## What to bring back

For each check that fails: what was done, what was seen, the lines of `journalctl -t sysdeck-wm -b` around it, and, for the screens, a photo. The results go in `wm-gaps.md` and the table of what was tried in `compositor.md`.
