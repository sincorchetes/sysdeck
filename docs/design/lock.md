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

## State

Built and tried 2026-12-11: nested on the user's NixOS, and in a virtual machine (`nix/tests/lock.nix`: a wrong password keeps it locked, the right one unlocks). **Not reviewed by anyone but its author**; it handles passwords, so it should be before it is relied on. **Not yet:** locking on idleness, lid or before sleep; several monitors have not been tried; packages other than NixOS.
