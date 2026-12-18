# Notifications and on-screen notices

Decided 2026-12-11 with the user: the notifications of `sysdeck-wm`. Read this before changing them; the rules in `AGENTS.md` still apply.

## The design

- **A program of its own, `sysdeck-notifyd`**, started by the compositor with a connection of its own, which is offered `layer-shell` (not the list of workspaces). It runs as the user, with no privilege. `SYSDECK_WM_NOTIFIER` names another program; empty is none.
- **It serves `org.freedesktop.Notifications`** on the session bus, as any program speaks it. It does not take the name from a daemon that already has it. It offers plain text only (`body`): no markup, icons, pictures or buttons; a left click closes a notification and is told to the program if it asked for the `default` action, a right click only closes it.
- **The pile** is at the top right: the newest first, at most 4 seen and 32 kept. A notification stays what it asks (at most 60 s; 6 s when it leaves it to us, 3 s if of low urgency). **Nothing stays for ever by default** (decided 2026-12-18, asked for by the user): a critical one, or one that asked for no end, goes after **30 s** if it is not clicked. **`[notifications]` of `config.toml`**: `timeout` (1 to 60 s, nothing chosen is 6) is how long a notification stays when the program leaves it to us (low urgency is never more than 3 s), and `sticky_timeout` (0 to 3600 s, nothing chosen is 30) is the time of those that would stay until clicked; **0 keeps the old rule, until clicked**. A number outside the range is dropped like every value of the file, and the file is read again for each notification, so a change is seen at once. A time that the program asks for (in milliseconds, at most 60 s) is what it gets. **The left button** closes it and takes the user to the program (if it asked for the `default` action); **the right button only closes it**, and the program is told it was dismissed, not clicked.
- **A passing notice** is at the bottom in the middle, one at a time, for 1.8 s, with a bar when it has a level. It is any notification with the hint `x-canonical-private-synchronous`, which is how volume tools send theirs; so are ours: `sysdeck --volume` and `--brightness` send the level (`crates/sysdeck/src/osd.rs`). Clicks go through it. It shows over a window that fills the screen; the pile does not.
- **Songs:** when a player (MPRIS) goes to another one, its title and who plays it are a passing notice. Not for what was already loaded when the session began. The players are followed by `sysdeck-mpris`, which the bar uses too.
- **The look** is that of the panels of the dashboard (the user's wish, 2026-12-11): a square of the base color, a thin line of the accent color around it (of trouble when critical) with corners all but square, the name of the program on the top line, and the monospace font. The password window looks the same. **The colors are those of the profile chosen in sysdeck** (`config.toml`), read again for each notice. Emoji need a color font (the NixOS module adds Noto Color Emoji).
- **Everything shown comes from outside**: texts are cut, control characters and the marks that turn text around are dropped, and tags are taken out.
- **Behind the lock nothing is shown**: the compositor draws only the locker.

## State and limits

Built 2026-12-11. **Not there:** a history, do not disturb, buttons, icons and pictures; a notification that expires while the screen is locked is not seen again; one screen; it is not started again if it dies.
