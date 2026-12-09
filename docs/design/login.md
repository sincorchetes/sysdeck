# Login screen

Decision records for the login manager that is meant to replace GDM. Read this before changing the area; the rules in `AGENTS.md` still apply.

## Login manager

Decided 2026-12-09, asked for by the user: a login screen that offers the desktop environments installed and scales with the screen. It is built in three parts, each its own change; **the first exists and the second is in progress**.

- **Base (first decision, superseded for the privileged part by "The login manager of our own" below): greetd and a greeter of ours.** `greetd` does PAM, opens the session in `systemd-logind` and starts it; the greeter runs without privileges and asks it, over `$GREETD_SOCK`, to log someone in. greetd stays a supported backend of the greeter until the manager of our own has passed the tests on a virtual machine, so there is always a way in.
- **The protocol is spoken by `sysdeck-greeter::ipc`, with no new dependency** beyond `serde` and `serde_json` (already in the build): a length of four bytes in the machine's byte order and a JSON message. What greetd says is untrusted: a message over 64 KiB or one that is not understood is an `io::Error`, never a panic.
- **The login is a state machine with no screen** (`sysdeck-greeter::login`): user, what PAM asks (a password hidden, or a visible code), then the session. Messages of PAM that ask nothing are answered with nothing and shown; a wrong password cancels the session and starts over; a greetd that never stops sending messages is cut off after 16. **Everything that comes from greetd or PAM and is shown is stripped of control characters and cut to 256 characters** (an escape sequence is not text). The name taken is at most 256 characters with no control characters, and an answer at most 1024.
- **The passwords are not cleared from memory** by us (no `unsafe`, no new dependency for it): the answer is a borrowed string that the screen owns, and it is dropped when the step ends. It is the same limit the polkit agent has.
- **Sessions** (`sysdeck-greeter::sessions`) are the desktop entries in the `wayland-sessions` folder of each data folder (`$XDG_DATA_DIRS`, and `/run/current-system/sw/share` for NixOS). A file is read up to 16 KiB, at most 128 files a folder and 64 sessions; `Hidden`, `NoDisplay` and a `TryExec` that is not found leave an entry out; the name is read in the language of the user (`Name[es_ES]`, `Name[es]`, `Name`) and has no control characters; `Exec` is split as the desktop entry specification says, field codes are dropped, and a line that is not understood leaves the entry out. greetd is told `XDG_SESSION_TYPE=wayland`, `XDG_SESSION_DESKTOP` and `XDG_CURRENT_DESKTOP` (from `DesktopNames`, plain characters only). **X11 sessions (`xsessions`) are not offered:** greetd starts a command and nothing of ours starts an X server for it.
- **Not part of it: ICC color profiles.** They make a monitor show colors exactly, which the compositor of a session does (through `colord`), not a login screen. If it is ever wanted it belongs to the sysdeck desktop session, not here.

- **The kiosk compositor is `cage`** (decided 2026-12-09), on every platform. It hosts one client and has no control socket or configuration, so the compositor that runs before anyone has logged in has the least surface; it is in EPEL 10, so it installs on AlmaLinux 10 (niri is not packaged there, and the login screen does not need it). Weston's `kiosk-shell` is the fallback if cage cannot give each monitor its own scale. greetd is not in EPEL either, which is one reason the manager is our own (below). The chain is `sysdeck-entryd` (or greetd) → `cage -s -- sysdeck-window --greeter` → `sysdeck-greeter`; `--greeter` runs the greeter, which sits beside the window, where the dashboard would be.

## The login manager of our own

Decided 2026-12-09, asked for by the user: sysdeck has its **own login manager**, `sysdeck-entryd`, and not greetd, with the most security we can give the one place where anyone can type at the machine before they are anyone. (The name is provisional.) It reverses the earlier rejection of a daemon of our own with PAM; the reasons that rejection gave (it is the hardest part to get right) are why this record is a threat model first and code after. greetd was also not packaged for EL.

The evidence for it (what greetd, OpenSSH, `login`, GDM, SDDM, LightDM and the Rust PAM crates do and lack, with file and line) is in `docs/design/login-audit.md`; the twelve requirements that come out of it are the list to check this design against.

### What is protected from whom

- **Anyone at the keyboard (or on the socket) must not get in without PAM saying yes**, learn which users exist, or guess passwords at speed.
- **The greeter is not trusted.** It draws the screen and may be compromised (it parses what the manager tells it, in a Wayland client). Whatever it sends is checked as if from outside.
- **A user must not choose what runs as them at login**: no command, no environment, no file of theirs decides it.
- **A mistake must not lock everyone out**: GDM and a text console stay available.

### The design

- **Privilege separation, as `sshd` does it.** Three kinds of process:
  1. `sysdeck-entryd`, the supervisor. It links **no PAM and no parser of passwords**: it listens on `/run/sysdeck/entry.sock` (mode 0600, owned by the greeter's user), checks the peer with `SO_PEERCRED`, and hands the connection to a worker. It never reads the conversation.
  2. A **worker** per login, a separate program started with a cleared environment, closed descriptors, `RLIMIT_CORE=0` and not dumpable (a password is never in a core file or open to ptrace). It runs the PAM conversation and, if PAM says yes, opens the session and drops to the user through `rustix` (no `unsafe` of ours).
  3. The **greeter** (`sysdeck-greeter`), as the user `sysdeck-greeter` (no home, no shell), in a `greeter`-class session of logind through its own PAM service, so the compositor gets the screen and the input from logind and not from root. That PAM service accepts only that user.
- **The greeter says which session, never what to run.** `StartSession` carries the **id** of a session; the manager finds the command itself in the `wayland-sessions` folders and only trusts a folder and a file that **root owns and nobody else can write**. A user cannot plant a session. The manager, not the greeter, sends the list to be shown. This is the main difference from greetd, where the greeter sends the command.
- **The protocol is ours**: a length of four bytes and JSON, a message of at most 64 KiB, one conversation at a time, a version in the first message, and anything not understood is an error and a closed connection. The messages are those of today (`CreateSession`, `PostAuthMessageResponse`, `CancelSession`) and a `StartSession` by id.
- **Brute force:** PAM decides, with `pam_faillock` in the stack and a fixed delay after a failure (`pam_faildelay`); at most 3 attempts per conversation and a limit of conversations per minute; **an unknown user goes through PAM like a known one and gets the same message**, so neither the words nor the time say which users exist. The screen does not list users: the name is typed.
- **Secrets:** passwords live in buffers that are cleared when dropped (the safe API of a small crate, whose `unsafe` is the dependency's; checked before it is added), never in an argument, an environment variable or a log. This reverses, for the login path, the limit the first record accepted.
- **Audit:** every attempt, success and end of session goes to the journal through `sysdeck-audit` (the name cut to a safe length, never the answer) and to the kernel's audit through PAM (`pam_loginuid`).
- **PAM:** its own service `/etc/pam.d/sysdeck-entry` for users (the system's auth stack, `pam_selinux`, `pam_loginuid`, `pam_limits` and `pam_systemd`) and another for the greeter's user. An expired password (`PAM_NEW_AUTHTOK_REQD`) is refused with a message to change it on a console; changing it here is not in the first version.
- **The binding to PAM is a dependency, behind a trait of ours** (fake in the tests), as the AGENTS.md rule for `unsafe` says. The crate is not chosen: its license (GPL-3 compatible), what it does and how it is kept are checked first. If none passes, the way forward is a new decision here, not `unsafe` of ours.
- **The unit** gives the supervisor only what it needs (setuid/setgid to start sessions, writing the audit), `NoNewPrivileges` where it does not break the session, a private `/tmp`, a read-only system and no network. The exact list is set by testing, each capability with its reason.
- **Fail-safe:** nothing here disables GDM or the getty on the other consoles. If the greeter crashes 3 times in a minute the start limit stops the unit, and **an `OnFailure=` brings back the `getty` that the unit replaced**, because a unit that only conflicts with the `getty` leaves its terminal blank (greetd, GDM and SDDM all do, see `docs/design/login-audit.md` Y-3). That has to be tried by killing the greeter in a loop on the virtual machine; the way out (Ctrl+Alt+F3, the previous generation, or GDM) is in the packaging notes. **To verify:** that a session survives a restart of the supervisor (it must live in logind's scope, not be a child of it).
- **Not in the first version:** autologin, X11 sessions, a list of users, changing an expired password, fingerprints. SELinux policy comes after the first run, with the VM in permissive.

### Plan, each its own PR, none touching a real login

1. `sysdeck-entry`: the protocol (moved from `sysdeck-greeter::ipc`), the trusted session catalog, the PAM trait with a fake, and the conversation steps on the manager's side. All of it testable with no privilege.
2. The PAM adapter and the worker.
3. The supervisor, its unit, users, PAM files and packaging (RPM first, tried on AlmaLinux 10).
4. The greeter speaks the new protocol (greetd stays as a backend).
5. VM tests: wrong password three times, locked and expired accounts, an unknown user, a planted session, a crashing greeter, a restart of the supervisor; then SELinux and the NixOS module.

### Planned (the screen)

1. **(built) The core:** protocol, sessions and the steps of a login, with tests against a fake greetd.
2. **The screen** (in progress). **Built:** `sysdeck-greeter::screen` (what the screen holds and its keys: user, password, session, Esc to start over; what is typed is cleared as soon as it is sent and the line is capped at 1024 characters) and `sysdeck-greeter::view` (the box in the middle, a secret shown as dots). **Built next:** the `sysdeck-greeter` binary and `sysdeck-greeter::run`, the loop that draws the screen and feeds it the key presses until greetd takes the session (the events come from a function, so tests script them; it ends with an error when the terminal or the events fail, and greetd starts the greeter again). The binary connects to `$GREETD_SOCK` before it takes the terminal, picks the language of the system and discovers the sessions. Tested against a greetd on the other end of a Unix socket (`tests/greetd_socket.rs`). **Missing:** the mouse, power off and reboot, `sysdeck-window --greeter` and the EDID scaling. The full design: a TUI (`sysdeck-greeter` binary) with the user, the password, the session to choose and power off or reboot (through logind), all clickable and with the keyboard. It is to be shown by `sysdeck-window --greeter`, which runs it where the dashboard would be, inside a kiosk compositor (cage or niri) started by greetd. **Scaling:** the window reads the physical size of each monitor from its EDID (`/sys/class/drm/*/edid`, read up to 32 KiB, size in centimeters) and its resolution and picks the size of the text from the density in pixels per inch, so a high-resolution laptop panel and a 1080p monitor show text of a similar size even when the compositor does not scale. A monitor that reports no size (or a nonsense one) gets the default size.
3. **The NixOS module** (`services.greetd`, off by default, reviewed before it is applied to a machine), and a test on a virtual machine before any real one. **GDM stays installed and is not turned off by the module**, so a login that does not work can be fixed from another session or with the previous generation.

**Not verified:** none of it has run against a real greetd yet.
