# Checklist: trying the sysdeck desktop session on a real laptop (NixOS)

Nothing of the session has been started on real hardware yet. Note the result of each step
(ok / fails / what it said) and paste the logs of section 6 back.

## 0. Before

- [ ] `programs.sysdeck.desktop.enable = true;` (and `programs.sysdeck.window.enable = true;`) in the configuration, then `nixos-rebuild switch`.
- [ ] A second way in (another TTY, `Ctrl+Alt+F3`) in case the session does not come up.

## 1. Start

- [ ] "sysdeck desktop" appears in the login screen.
- [ ] It starts niri (not a black screen, not back to login).
- [ ] `echo $NIRI_CONFIG` in a terminal points to sysdeck's configuration.
- [ ] After logging out, `systemctl --user show-environment | grep NIRI_CONFIG` prints nothing.

## 2. Keys

- [ ] `Super+Return` opens a terminal window at half the width; a second one fits beside it.
- [ ] `Super+Space` opens the modules.
- [ ] `Super+D` opens the launcher; `Esc` closes it; starting an app closes it.
- [ ] `Super+Alt+L` locks (swaylock); the password unlocks.
- [ ] Brightness keys change the screen and the keyboard light (also while locked).
- [ ] `Ctrl` with `+`, `-`, `0` or the wheel zooms the text of the window.

## 3. Session services

- [ ] `systemctl --user status sysdeck-sessiond mako` are active.
- [ ] `systemctl --user start sysdeck-lock.service` locks the screen and the unit goes active.

## 4. Lid, idle, battery (needs the laptop)

- [ ] In the Power panel, `i` opens the form and offers only what logind says it can do.
- [ ] Choose "suspend" for the lid on battery, close the lid: it suspends and wakes; the screen was locked first.
- [ ] `systemd-inhibit --list` shows the `handle-lid-switch` inhibitor of sysdeck-sessiond **only while a lid choice is set**. *(Open question: does logind let a user service take it?)*
- [ ] Choose "nothing" again: the inhibitor is gone.
- [ ] Idle: set 1 minute of idle to lock; stay still: it locks. A video that inhibits idleness keeps it from locking.
- [ ] Battery at 15 %: a notification and the chosen action (try with a low threshold if possible).
- [ ] Unplug and plug the charger: with automatic management on, the profile follows (`full-performance` / `balanced`).

## 5. Battery files (laptops with charge limits)

- [ ] Power panel shows *Battery charge* only if your model has the files; `limit-80` takes effect (`cat /sys/class/power_supply/BAT*/charge_control_end_threshold`).

## 6. Logs to bring back

```sh
journalctl --user -b -u sysdeck-sessiond -u sysdeck-lock -u mako --no-pager | tail -100
journalctl --user -b -t niri --no-pager | tail -100
journalctl -b -u 'sysdeck*' --no-pager | tail -100
systemd-inhibit --list
```
