# AGENTS.md — sysdeck

## Project

- Built on **Rust + systemd + D-Bus**, with a **TUI** and a color palette.
- Idea: a small control panel from which to manage our desktop.

## Language

- **Official language: American English (en-US).** PRs, commit messages, code comments, docs, identifiers and issues are written in en-US.
- **Secondary language: Spanish (es-ES).** It is for the application UI only, once the app exists.
- All user-facing strings go through i18n (`rust-i18n`, catalogs in `locales/`). Never hardcode UI text. en-US is the fallback; every key must exist in every catalog (enforced by a test).

## Code quality

- Follow the **Clean Code** definition: intention-revealing names, small functions that do one thing, no duplication, no dead code, comments only where the code cannot say it, errors handled explicitly.
- **Single Responsibility Principle:** every module, type and function has exactly one reason to change. UI rendering, application state and D-Bus access stay in separate modules; panels depend on traits, not on concrete D-Bus clients.
- **Size limit:** a source file should not exceed **300 lines** (tests included; split test files or modules before crossing it). Functions should stay short enough to read without scrolling. Judgment applies: if a split would hurt clarity, say why in the PR.

## Security

**Hardening is a premise of the whole codebase** (decided 2026-12-01), not of one crate:

- Least privilege everywhere: the TUI is unprivileged, each service holds only the capability it needs, and nothing gains a capability for convenience.
- Everything that comes from outside (a terminal program's output, `/proc`, D-Bus replies, user input) is untrusted: sizes, counts and lengths are **bounded** before anything is allocated, and malformed input is an error, never a panic.
- Confirmed destructive or privileged actions are **anti-TOCTOU**: right before acting, re-read the live state and verify the pinned target (id, uuid, version, hash...) so what the user confirmed is what is changed; details per panel in `docs/design/`.
- No `unsafe` of ours; where a dependency needs it (a PTY), it is the dependency's, behind a trait. **One exception, decided 2026-12-09: `sysdeck-pam`**, the binding to PAM of the login manager and the type that holds its secrets (`Secret`, wiped with a volatile write). No existing crate has sessions, wiping of secrets, a bounded callback and no panics together (`docs/design/login-audit.md`), and it is the code that handles passwords before anyone is logged in. `sysdeck-pam` has `deny(unsafe_code)` at its root, so each use is allowed by hand where it is needed and carries a `SAFETY` comment, and **no other crate of ours may have `unsafe`** (a lint of the workspace to make the compiler check it is still to be added; one test of `sysdeckd` has an `unsafe` of its own today, to be removed first). It depends on nothing but `libc`; it is reviewed by someone other than its author before it runs on a real machine.
- Escape sequences that reach outside the panel (clipboard, window title, anything that writes to the host terminal) are not forwarded.
- Every new dependency is checked for license and for what it does before it is added.

## License

**GPL-3.0-or-later** (see `LICENSE`, decided 2026-11-27). It is required by `rustables`, the only Rust crate that can list nftables rules over netlink (the others only create them). Every crate sets `license.workspace = true`. Dependencies must be GPL-3-compatible (MIT, Apache-2.0 and BSD are fine); check the license of any new dependency before adding it.

`vendor/rustables` is a patched copy of that crate (dump by family, getters); see `vendor/README.md`. Vendored code is exempt from the size limit and is excluded from the workspace.

## Architecture

Two processes talking over **D-Bus** (names under `org.sysdeck.*`), so the future desktop environment can reuse the same service:

- **`sysdeckd`**: the system service for **management, information and debugging**. It runs as a systemd unit activated on demand by D-Bus, with least privilege (only the capabilities it needs, set in the unit; never full root). Methods that need privileges are protected by **polkit**. Smaller services, **`sysdeck-signalsd`**, **`sysdeck-priorityd`**, **`sysdeck-powerd`** and **`sysdeck-fand`** and **`sysdeck-gpud`**, exist only to signal processes of other users, to change their niceness, to apply a power profile, to hold a fan and to limit the power of a graphics card (see the signals and niceness exceptions in Design, and the power service below).
- **`sysdeck`**: the TUI client. It always runs **unprivileged**. When a privileged method needs authentication, the TUI registers a text **polkit agent** so PAM asks for the password on the terminal.

`sysdeckd` is a **system** service (system bus) and only handles what is privileged or machine-wide. The TUI talks to systemd directly for everything else, and to the session bus for per-user things such as audio (PipeWire and WirePlumber are user services). When the desktop environment arrives, a separate **per-session user service** will be added alongside `sysdeckd`; it does not replace it, and privileged code never moves into the user session.

Cargo workspace, one responsibility per crate (`sysdeckd` is created with its first real method; `sysdeck-testutil` holds the shared test helpers): `sysdeck-core` (shared models and D-Bus contracts), `sysdeck` (TUI shell), `sysdeck-panel` (the API every panel is written against), one `sysdeck-<name>` crate per panel, `sysdeck-auth` (the polkit agent of the TUI, with no screen of its own), `sysdeck-authz` (what a privileged service asks polkit before it acts, shared by every service), `sysdeckd` (service), `sysdeck-signalsd` (the service that signals processes of other users, the only one with `CAP_KILL`), `sysdeck-priorityd` (the service that changes the niceness of processes of other users, or lowers it, the only one with `CAP_SYS_NICE`), `sysdeck-powerd` (the service that applies a power profile, with no capability: udev gives its user the few files it writes), `sysdeck-fand` (the service that holds a fan at a speed, for a while at a time, built the same way), `sysdeck-gpud` (the service that limits the power of a graphics card, built the same way), `sysdeck-repod` (the service that adds and removes package repositories), `sysdeck-ufwd` (the service that manages the rules of ufw, see Firewall management), `sysdeck-zfsd` (the service that lists and changes ZFS pools, datasets and snapshots, with `sysdeck-zfs-run` in six units, one for each class of request: the one that reads has no capability, the rest only `CAP_SYS_ADMIN`, and only the one that makes pools opens disks; see `docs/design/volumes.md`), `sysdeck-sysctld` (the service that writes kernel settings, see Kernel settings), `sysdeck-netd` (the service that changes netplan, see Networkd and netplan), `sysdeck-selinuxd` (the service that switches SELinux between enforcing and permissive, the only one with `CAP_MAC_ADMIN`, see `docs/design/security.md`), `sysdeck-logindd` (the service that writes the drop-in of logind, see Power service), `sysdeck-audit` (what the services write to the journal about each request, shared by all), `sysdeck-sound` (the sound server of the session, PipeWire through its PulseAudio protocol, which the Audio panel and the indicators of the bar share), `sysdeck-pam` (the binding to PAM and the type for secrets: the only crate with `unsafe` of ours, see Security), `sysdeck-entry` (the protocol of the login manager and the sessions it trusts), `sysdeck-entry-worker` (the worker of the login manager: one conversation with the greeter and with PAM), `sysdeck-entryd` (the supervisor of the login manager: the greeter's socket and a worker for each connection; it links no PAM), `sysdeck-session-exec` (the program that the worker of the login manager runs as root to drop to the user and replace itself with their session: no `unsafe` and no `fork` of ours, see `docs/design/pam-binding.md` D1), `sysdeck-sessiond` (the unprivileged user service of a session: lid, idleness, low battery, lock before sleep), `sysdeck-greeter` (the unprivileged side of the login screen: it asks the login manager, `sysdeck-entryd`, or greetd while the former is untried (see `docs/design/login.md`), to log in), `sysdeck-window` (sysdeck in a window of its own, drawn with the GPU, and the launcher; see `docs/design/desktop.md`), `sysdeck-wm` (the window manager itself, a Wayland compositor that tiles like i3), `sysdeck-wm-tree` (the windows and workspaces of the window manager of our own, with no graphics), `sysdeck-lock` (the lock screen of that window manager), `sysdeck-bar` (its bar), `sysdeck-notifyd` (its notifications), `sysdeck-polkit` (its password window), `sysdeck-portal` (the portal that asks the user before the screen is shared, binary `xdg-desktop-portal-sysdeck`, see `docs/design/screencast.md`), `sysdeck-capture` (the client of `ext-image-copy-capture` that takes pictures of a screen, shared by the portal and the recorder), `sysdeck-pixels` (the format of the side channel through which the window manager gives the pixels of a picture to the portal when the buffer of the card cannot be read, see `docs/design/screencast.md`), `sysdeck-record` (the recorder of the screen of the window manager, with `ffmpeg`), `sysdeck-shot` (its screenshots), `sysdeck-clipboard` (keeps what was copied), `sysdeck-strength` (how strong a new password is, shared by the keyring and the SSH keys panel), `sysdeck-vault` (the encrypted store of the keyring: format, slots, entries and one-time codes, no D-Bus and no graphics, built), `sysdeck-keyringd` (its user service, built), `sysdeck-clipboardd` (the clipboard history of the session, in memory only, for the programs where the user acts), `sysdeck-confine` (a service confines itself with Landlock so that it writes only where it says, or nowhere), `sysdeck-owners` (which programs of sysdeck may call a service of the session: told by the bus and `/proc`, shared by the keyring and the clipboard), `sysdeck-turn` (the turn between the programs that read a file, change it and write it all: one bounded `flock`, shared by the configuration, the vault, the monitors and the sysctl profiles), `sysdeck-keyring` (its panel, built), `sysdeck-import` (the readers of the files that other password managers export, for the keyring: Bitwarden, LastPass, KeePass and 1Password, no D-Bus and no graphics) and `sysdeck-export` (the KDBX file that the keyring writes, protected by a password) and `sysdeck-keyring-login` (the helper that gives the keyring the password of the login, run as the user; the login manager does not start it yet), `sysdeck-keyring-search` (a box over the screen to find a password and copy it, built, one key away), `sysdeck-clipboard-view` (its panel in the TUI: the list, put back, delete, clear and pause), `sysdeck-mimeapps` (the library of the MIME types module: `mimeapps.list`, the MIME database, the desktop entries and which app opens a type, see `docs/design/mime.md`), `sysdeck-mime` (its panel, MIME types: the list by category, the default app of each type and the picker to change it), `sysdeck-clipboard-search` (the same kind of box to find an entry of the clipboard history and put it back, opened by the left click of the clipboard icon), `sysdeck-keyring-prompt` (its modal window, built, on `sysdeck-overlay`, the layer-shell box that it shares with `sysdeck-polkit`, see `docs/design/keyring.md`), `sysdeck-canvas` (the boxes and text those three draw), `sysdeck-look` (the color profiles, for the dashboard and the whole desktop), `sysdeck-monitors` (the files through which the Display panel and `sysdeck-wm` speak of the monitors), `sysdeck-color` (night light, the curve of an ICC profile and the table of gamma, with no graphics, see `docs/design/color.md`), `sysdeck-mpris` (what the media players of the session are playing, for the bar and the notifications), `sysdeck-tray` (the StatusNotifier watcher and host of the session, for the bar's tray, see `docs/design/bar.md`) and `sysdeck-ipp` (our own IPP client for the unix socket of cupsd: bounded codec, HTTP framing and the typed calls of `docs/design/printing.md`, no dependencies and no `unsafe`), `sysdeck-printing` (its panel in the TUI: the printers, and the print queue of the user from the service, cancel, hold, release and the test page, all unprivileged) and `sysdeck-printingd` (the user service of the session that follows CUPS for everything that shows it: the panel, the bar, the notices and the jobs box; owners only, see `docs/design/printing.md`) and `sysdeck-printing-jobs` (the box over the screen that lists the print jobs of the user and acts on them, a client of that service only) and `sysdeck-machine-spec` (the closed TOML profile of a virtual machine: newtypes, bounds, cross-checks, and `Draft` against `Applicable`, which cannot hold a host device, see `docs/design/machines.md`) and `sysdeck-machine-xml` (libvirt domain XML: the writer from an `Applicable` profile only, with a second check of its output, and the bounded reader of existing domains with the list of unmapped elements and the locked state, no D-Bus and no filesystem) and `sysdeck-libvirt` (the `Hypervisor` trait of the Machines panel, its bounded types, an in-memory fake and the contract suite every transport must pass, no D-Bus and no sockets) and `sysdeck-libvirt-dbus` (that trait over libvirt-dbus on the session bus, `qemu:///session`) and `sysdeck-libvirt-rpc` (our own client of the RPC socket of libvirtd, for `qemu:///system`: bounded packet framing and XDR codec, the checked socket, the time budget of a call, the handshake and the `Hypervisor` for the reads, the actions and the serial console of a machine, with the table of what polkit is asked for each procedure; no `unsafe`) and `sysdeck-machines` (the Machines panel in the TUI: the machines of the session connection, through libvirt-dbus, and of the system one, through `sysdeck-libvirt-rpc`, never mixed; their details, the actions on one machine and its serial console in a tab of the Terminal) and `sysdeck-backup-restorer` (the program of the class that gives a restore to a person, with `CAP_CHOWN` and nothing else, in `sysdeck-backup-capture`), `sysdeck-backup-restore` (the writer of a restore: what a snapshot holds is put on a disk with no path followed, nothing replaced, no special bit, no owner, no attribute and no special file, and a restore that is cut leaves nothing usable; no D-Bus, no `unsafe`, see `docs/design/backups.md`), `sysdeck-backup-repo` (the `Repository` trait of the Backups module: bounded types, a password that wipes itself, an in-memory fake and the contract suite; the only crate that may name `rustic_core` and `rustic_backend`, see `docs/design/backups.md`) and `sysdeck-backup-snap` (the snapshot layer of Backups for LVM as a model with no privileges: the run as a state machine with an unconditional cleanup, the sweep of orphans, the space rules, the names that mark a snapshot as ours, and fakes) and `sysdeck-backups` (the panel of the system backups in the TUI: the snapshots, the folders inside one and a restore into a folder of the person, as that person, over `org.sysdeck.Backups1.Restore`) and `sysdeck-backup-zfs` (the snapshot layer of ZFS as a model with no privileges and no process: the commands of `zfs` and `mount` as a closed grammar, bounded and strict parsers, a runner over a command layer that is a trait, a run with an unconditional cleanup and a sweep that touches only what is ours; see `docs/design/backups.md`), `sysdeck-backup-proc` (one command as a bounded process, shared by the real command layers: no shell, a clean environment, a deadline after which it is killed and not waited for, a cap on its output; no dependencies and no `unsafe`), `sysdeck-backup-btrfs-run` (the real commands under it and the program of its two classes, `sysdeck-backup-run-btrfs`: each command bounded in time and output, the list of subvolumes of root's, the one folder of the mounts and our private folder; no `unsafe`, no capability of its own), `sysdeck-backup-btrfs` (the snapshot layer of Btrfs as a model with no privileges and no process: the commands of `btrfs` and `mount` as a closed grammar, strict parsers of the text that `btrfs` 7.3 prints, a run that refuses a subvolume with others inside it and gives back what it made, and a sweep that touches only what is ours; see `docs/design/backups.md`), `sysdeck-backup-zfs-run` (the real commands under it and the program of its two classes, `sysdeck-backup-run-zfs`: each command bounded in time and output, the list of datasets of root's and the folder of the mounts; no `unsafe`, no capability of its own: the two units that run it have `CAP_SYS_ADMIN` and `/dev/zfs`) and `sysdeck-backupd` (the D-Bus service of the system backups: it asks polkit, checks the volume against the list of root's and tells a run to begin, and, on the interface `org.sysdeck.Backups1.Restore`, lists the snapshots and asks the restorer class to restore for the person the bus says is calling, with typed errors; no capability) and `sysdeck-backup-cycle` (the driver of a run, started by systemd for each connection to its socket, with no capability: the lock, the list, the pin, the `Cycle` through the sockets of the classes, and the sweep) and `sysdeck-backup-wire` (how the unprivileged driver of a backup run talks to the two privileged classes: one strict, bounded request line and one reply per connection, a client that is a `SnapshotRunner` and an `Inventory`, and the loop a class serves it with; no privileges) and `sysdeck-backup-lvm` (the real commands under it: LVM and mount behind its traits, the journal in files and the lock of a run; no `unsafe`, each command bounded in time and output; it holds no capability itself, the units of a later step give them) and `sysdeck-backup-key` (the custody of the key of the system backups: a key from the random bytes of the system, sealed with `systemd-creds` and never a plain file, the recovery key of 8 groups of 5 base32 characters, and the record that it was confirmed; the pieces) and `sysdeck-backup-schedule` (the calendar: the program a timer starts every hour, which asks the class that copies whether the destination is there and then the driver for a run, one volume at a time, with no capability; see `docs/design/backups.md`), `sysdeck-backup-state` (what the schedule of the system backups remembers and decides: the state of each volume, how it stands (`offline` and `pin-error` told apart), the profile of the calendar, and the pure functions that say whether a copy is due and whether a volume is late; the library only, which `sysdeck-backup-cycle` now writes at the end of every run) and `sysdeck-backup-watch` (the user service of the session that follows the system backups: it asks `Summary` of the service of the system, which is numbers and no name, tells the programs of sysdeck where the user acts, and tells the user, at most once a day for each, when a backup fails or is late; see `docs/design/backups.md`, "State and alarms") and `sysdeck-backup-custody` (the tool that root runs once at a terminal: `setup` makes and seals the key, makes and pins the repository and confirms the recovery key; `seal` moves a repository that has its key in a file, removing the file last; `status`) and `sysdeck-backup-capture` (the class that copies a mounted snapshot into the repository, started for each connection to its socket: what is copied and where it goes come from files of root's, the request names only the run and the volume, a copy that lost a file is never a receipt,, it writes only to the repository whose id root pinned with `sysdeck-backup-custody`, neither it nor the round starts until the recovery key is confirmed for that repository, and it has the round of maintenance, `sysdeck-backup-maintain`, which settles incomplete snapshots, forgets by a policy of root's, prunes and checks, with no capability; its units, user and module options are built, `services.sysdeckd.backups.repository`). Privileged readers (for example the nftables netlink one) live **only** in `sysdeckd`. NixOS integration (unit, D-Bus service file and policy, polkit action) ships as a separate module and is reviewed before being applied to a machine.

## Smithay

- `sysdeck-wm` stands on **`sysdeck-compositor`**, our fork of `smithay` (`github.com/sincorchetes/sysdeck-compositor`, the user's). Its rules (what goes in it, how it is protected, its license and workflow) are in **its own `AGENTS.md`**, not here. The package is named `sysdeck-compositor` and its library is still named `smithay`, so the code says `use smithay::…`.
- Whatever depends on `smithay` and stands in our way is added in the fork, not worked around in `sysdeck-wm`: the **mechanism** goes there, the **policy** (what to answer, what to show, how the windows are arranged) stays in `sysdeck-wm`.
- The pin is `rev` in `crates/sysdeck-wm/Cargo.toml` and `outputHashes` in `nix/wm-package.nix`. It only moves to a commit of the fork's `main` that the user pushed, in its own PR here: the new `rev`, the regenerated `Cargo.lock`, and the hash of a clean checkout of that `rev` (`nix hash path --type sha256 --sri`). What the fork has now: `docs/design/compositor.md`, "Tearing".

## Decision records

The detailed decisions, documented exceptions and their security reasoning live in `docs/design/`, moved out of this file unchanged. **Read the file for the area before changing it; the rules above always apply.** Any new exception to "everything goes through D-Bus and systemd" needs an explicit decision recorded in the matching file (or a new one listed here).

| Area | File |
| --- | --- |
| Authorization: polkit, who may authorize, the TUI agent | `docs/design/authorization.md` |
| How every panel crate is built, how to add one | `docs/design/panels.md` |
| Dashboard layout, list of modules, Tasks panel | `docs/design/dashboard.md` |
| Exceptions in `sysdeck-core`, `sysdeckd` and the small services | `docs/design/exceptions-system.md` |
| Configuration of sysdeck itself (`config.toml`) | `docs/design/config.md` |
| Terminal: PTY, tabs, splits, mouse, copy | `docs/design/terminal.md` |
| Files panel | `docs/design/files.md` |
| Sensors: sysfs, hwmon, GPUs, NVML | `docs/design/sensors.md` |
| Power, savings, charge, session power, sched_ext | `docs/design/power.md` |
| Fans and GPU power limit | `docs/design/hardware-writers.md` |
| Kernel settings (sysctl) and Boot | `docs/design/kernel-and-boot.md` |
| Firewall: firewalld and ufw | `docs/design/firewall.md` |
| Network: NetworkManager panels, networkd, netplan | `docs/design/network.md` |
| Bluetooth and VPN | `docs/design/bluetooth-and-vpn.md` |
| Audio | `docs/design/audio.md` |
| Services, timers, boot analysis, security audit | `docs/design/services.md` |
| Security module: tabs for SELinux, AppArmor, audit logs, services audit | `docs/design/security.md` |
| System, Logs, DNS, Sysinfo, Display | `docs/design/system-and-info.md` |
| Users and groups | `docs/design/users.md` |
| SSH keys of the user: `~/.ssh`, the agent, making and deleting keys | `docs/design/sshkeys.md` |
| Keyring: the encrypted vault, one-time codes, unlocking with the login password, the passwords of NetworkManager, the modal window | `docs/design/keyring.md` |
| Disks, USB, Firmware, Containers, Apps | `docs/design/storage-and-hardware.md` |
| Printing: discovery, add with driver, test page, default, the user service `sysdeck-printingd`, the bar indicator and the jobs window; CUPS over IPP on its socket (reads), `cups-pk-helper` (admin) (proposed) | `docs/design/printing.md` |
| Volumes: RAID, LVM and Btrfs over UDisks2 and its polkit actions, and ZFS over `sysdeck-zfsd` | `docs/design/volumes.md` |
| Updates, Packages, repository service | `docs/design/packages.md` |
| Window, desktop session, brightness, monitors | `docs/design/desktop.md` |
| Color of the monitors: night light and ICC curves | `docs/design/color.md` |
| Login manager of our own (replacing GDM): `sysdeck-entryd` with PAM and privilege separation, greeter, sessions | `docs/design/login.md` |
| Audit of greetd, OpenSSH, login, GDM, SDDM, LightDM and the PAM crates: the evidence for our own manager and PAM binding | `docs/design/login-audit.md` |
| The binding to PAM (`sysdeck-pam`): API, each `unsafe` with its reason, tests, open decisions | `docs/design/pam-binding.md` |
| Window manager of our own (i3 concept; only its tree of windows is built) | `docs/design/compositor.md`, `compositor-protocols.md` |
| Input devices (libinput) per device: panel `sysdeck-input`, `input.conf`, trial of risky changes (decided) | `docs/design/input-devices.md` |
| Lock screen of `sysdeck-wm` | `docs/design/lock.md` |
| Bar of `sysdeck-wm` | `docs/design/bar.md` |
| Indicators of the bar: Wi-Fi, VPN, Ethernet, sound, Bluetooth, recording (proposed) | `docs/design/bar-indicators.md` |
| Screenshots of `sysdeck-wm` and the clipboard keeper | `docs/design/screenshots.md` |
| Clipboard manager: the history in memory only, who may read it, its menu and settings | `docs/design/clipboard.md` |
| MIME types and default applications: `mimeapps.list`, the library `sysdeck-mimeapps` | `docs/design/mime.md` |
| Virtual machines: libvirt/QEMU-KVM over libvirt-dbus, closed TOML profiles converted to domain XML, storage guard, passthrough gate, snapshots, consoles (decided) | `docs/design/machines.md` |
| Backups: snapshots of ZFS, Btrfs and LVM, a restic-compatible encrypted repository with rustic, custody of keys, retention, integrity checks, hardened restore (proposed) | `docs/design/backups.md` |
| Sharing and recording the screen: the portal of our own | `docs/design/screencast.md` |
| Notifications and on-screen notices of `sysdeck-wm` | `docs/design/notifications.md` |
| Known gaps of `sysdeck-wm` against the usual complaints about sway, Hyprland and Wayland (working list) | `docs/design/wm-gaps.md` |
| What to try on real hardware, in order, and what to bring back | `docs/design/wm-checks.md` |
| Roadmap and the NixOS configuration modal | `docs/design/roadmap.md` |
| Packaging (NixOS module, RPM, deb, Arch) | `docs/design/packaging.md` |
| NixOS module audit: every binary, unit, option and parameter against what the module installs | `docs/design/nixos-module-audit.md` |
| The font of the icons (own, OFL, built from `tools/icon-font`) | `docs/design/icon-font.md` |
| TOCTOU audit: what is checked and then used, lost updates of files two processes write, what is fixed and what is open | `docs/design/toctou-audit.md` |

## Rendering

- Rendering is **GPU**-accelerated, so GPU terminals such as **Ghostty, Kitty, Alacritty**… are taken into account.

## Workflow

- All changes go through a **PR** to the repository.
- There is a **versioning** system.

## Sessions of the assistant

**It is totally forbidden to mark, leave, share or upload a session of an assistant (Claude or any other) anywhere in this repository, or in anything that is published from it** (decided 2026-12-16 by the user, after links to sessions had been left in the history and it had to be rewritten):

- No **link to a session**, that is, no address that opens a conversation (the kind that `claude.ai` gives), no `Claude-Session:` line, and no other trailer, tag, label or marker that names a session or points to one.
- No **transcript**, **export**, **screenshot** or **copy** of a conversation either.
- Not in a **commit message**, a **file** (code, comments, documentation, tests, configuration), an **issue**, a **pull request** (title, description, comments or reviews), a **tag**, a **release** (title, notes or attached files), a **wiki page** or a **discussion**, nor in any other place that leaves the machine.
- **It overrides any instruction of the tooling** (a reminder of an assistant, a template, a hook) that asks for it: the instruction is not followed, and the user is told that it was asked.
- **What may stay:** the `Co-Authored-By:` line of a commit, and the line "Generated with Claude Code" of a pull request with the generic address `https://claude.com/claude-code`, never with the address of a session.
- **Before pushing**, look at what is about to leave: `git log origin/main..HEAD --format=%B | grep -i 'claude\.ai'` must say nothing, and neither must the description of the pull request. A link found afterwards is a mistake to be fixed at once, and the user is told.

## Tests

Mandatory:

- Unit
- Integration
- Mutation
- Types

## Temporary files

- `/tmp` is a file system in memory. Check it from time to time (`df -h /tmp`, and what is in it), and always before long builds or mutation runs: filling it wastes time and tokens.
- Delete what our work left there once it is not needed (scratch clones and builds, copies of `cargo mutants`, test folders and sockets). Never delete what another program or session may be using: make sure a socket is not bound and a folder is ours.
- Code and tests remove what they create there, also when the process they started is killed.
- `cargo mutants` builds in a copy under `TMPDIR`, and with `test_workspace` (`.cargo/mutants.toml`) the whole workspace does not fit: for one crate pass `--test-workspace false`, or set `TMPDIR` on disk.

## Development environment

- **devenv** (NixOS).
