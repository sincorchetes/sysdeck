# Lock screen

Decided 2026-12-10, asked for by the user: sysdeck has its own lock screen, for `sysdeck-wm`. Read this before changing it; the rules in `AGENTS.md` still apply. How the compositor behaves while locked is in `compositor.md`.

## What is protected from whom

Someone at the keyboard of an unattended session must not see its windows nor reach them without the password of its user. It is not a defence against a program already running as that user.

## The design

- **The protocol is `ext-session-lock`**, offered by the compositor only to the locker it starts (a connection of its own). The compositor keeps the screen locked whatever happens to the locker, so a crash of ours never unlocks.
- **`sysdeck-lock` runs as the user**, with no privilege: `pam_unix` checks the password through its own helper (`unix_chkpwd`). It unlocks only when PAM's authentication succeeds; any other result, an error included, keeps it locked. No account step: the user is already logged in.
- **PAM service `sysdeck-lock`**, with a 2 second wait after a wrong password. **Without its file the locker refuses to lock**, because PAM would then refuse every password and nobody could get back in.
- **The user is the one who runs it** (`getuid`), never one named by the environment. `SYSDECK_LOCK_PAM_SERVICE` names another service for trying it where ours is not installed; whoever can set it can as well choose which locker runs.
- **The password** is kept in a `Secret` of `sysdeck-pam`, wiped when dropped; the process is not dumpable and writes no core file. **Limit:** the keyboard library gives each key as a string of its own, which is not wiped.
- One mark is drawn for each character, at most 32. The words are in `crates/sysdeck-lock/locales`.
- Dependency: `smithay-client-toolkit` (MIT), already in the build through `winit`.

## Locking by itself

Built 2026-12-11, asked for by the user. **`sysdeck-sessiond` decides when** (idleness, before sleeping, the choices of the Power module), as on niri; only the way of asking differs:

- **`sysdeck-wm` listens to the `Lock` signal of its session in `systemd-logind`** and starts the locker. It is the standard way (`loginctl lock-session` works too), it is not a command socket, and all it can do is lock. **`Unlock` is not listened to.** Only on the bare screen: nested, the session is the host's.
- **It tells logind when the screen is locked** (`SetLockedHint`, after a frame without the windows was drawn). `sysdeck-sessiond` waits for that, at most 4 seconds, before it lets the machine sleep. The bus is spoken to on threads of their own.
- **Idleness is `ext-idle-notify`**, and a window that is seen may hold it off (`idle-inhibit`: a video). Both are written or wired in `crates/sysdeck-wm/src/idle.rs`; at most 64 watches and 64 inhibitors.
- **The NixOS session** runs its own unit, `sysdeck-wm-sessiond.service`, and locks after **10 minutes** where no time was chosen (`programs.sysdeck.wm.session.lockMinutes`, `null` for none), because nothing else would. The Power module does not show that default.

## State

Built and tried 2026-12-11: nested on the user's NixOS, and in a virtual machine (`nix/tests/lock.nix`: a wrong password keeps it locked, the right one unlocks). **Not reviewed by anyone but its author**; it handles passwords, so it should be before it is relied on. Locking when logind asks and after a minute of idleness was tried in a virtual machine (`nix/tests/wm-session.nix`). **Not tried:** a real suspend or lid; several monitors have not been tried; packages other than NixOS.

## Dimming

Built 2026-12-12, asked for by the user. `sysdeck-sessiond` has a third step in its plan of idleness: **30 seconds before the lock** (`DIM_LEAD_SECONDS`, in `sysdeck-core`) it lowers the backlight to 30 % of what it is, and gives it back, as it was, when anybody touches the machine (`ext-idle-notify` says `resumed` for that step only). It is done with `SetBrightness` of the session in logind, as the Display panel does, never by writing to `/sys`; what is read from `/sys/class/backlight` is bounded (64 bytes, plain names only), the backlight with the most steps is the one used (the first by name when they tie), and a light set by somebody else while it was dimmed is theirs and is not restored over. There is a dimming only when there is a lock to come: with no time to lock set there is nothing to warn of. **Monitors on a cable** (the tower with its graphics card, a television) have no backlight, so there the compositor draws darker: at the same moment `sysdeck-sessiond` writes the file `dim` in the folder of the session (`$XDG_RUNTIME_DIR/sysdeck-wm/<display>/dim`, the same folder as `seen` and `trial`, with a number that is new each time), and `sysdeck-wm` puts a black veil, seven parts in ten, in front of everything on every monitor that is not built into the machine (`eDP-`, `LVDS-`, `DSI-`; those have the backlight). The veil is also over the lock screen. **Anybody's first key or move of the pointer lifts it at once, in the compositor, with no word from sysdeck-sessiond**, and the file still being there does not bring it back (it is the number that makes a request); the service takes the file away when it hears that somebody is back. A file left by a service that died is lifted by the same first key. **Its time** (built 2026-12-13) is chosen in the Power module, per supply: `dim_minutes` in `[session_power]`, empty meaning the 30 seconds before the lock above and `0` meaning never.

**Games** (2026-12-13): `sysdeck-wm` counts a window that is seen and fills its screen as asking to be left on, as a video does with `idle-inhibit`, because games do not ask; so neither the dimming nor the lock comes while one is played.\n\n## Look\n\nBuilt 2026-12-12, asked for by the user: the lock screen has the **look of the login screen** and of the password window: a box in the middle of the screen, 480 pixels wide, with the thin line in the accent color and its name on the top line (`Locked`), the monospace font of the dashboard, and in it `User: alice`, `Password: ••••` with a cursor, and one line that says how it went (muted, or in the color of errors). The box is drawn by the same canvas as the rest of the desktop (`Canvas::panel_at`, `Writer::title_in`). It does not show how many characters the password has beyond 32.
