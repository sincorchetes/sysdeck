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

## License

**GPL-3.0-or-later** (see `LICENSE`, decided 2026-11-27). It is required by `rustables`, the only Rust crate that can list nftables rules over netlink (the others only create them). Every crate sets `license.workspace = true`. Dependencies must be GPL-3-compatible (MIT, Apache-2.0 and BSD are fine); check the license of any new dependency before adding it.

`vendor/rustables` is a patched copy of that crate (dump by family, getters); see `vendor/README.md`. Vendored code is exempt from the size limit and is excluded from the workspace.

## Architecture

Two processes talking over **D-Bus** (names under `org.sysdeck.*`), so the future desktop environment can reuse the same service:

- **`sysdeckd`**: the system service for **management, information and debugging**. It runs as a systemd unit activated on demand by D-Bus, with least privilege (only the capabilities it needs, set in the unit; never full root). Methods that need privileges are protected by **polkit**. Two smaller services, **`sysdeck-signalsd`** and **`sysdeck-priorityd`**, exist only to signal processes of other users and to change their niceness (see the signals and niceness exceptions in Design).
- **`sysdeck`**: the TUI client. It always runs **unprivileged**. When a privileged method needs authentication, the TUI registers a text **polkit agent** so PAM asks for the password on the terminal.

`sysdeckd` is a **system** service (system bus) and only handles what is privileged or machine-wide. The TUI talks to systemd directly for everything else, and to the session bus for per-user things such as audio (PipeWire and WirePlumber are user services). When the desktop environment arrives, a separate **per-session user service** will be added alongside `sysdeckd`; it does not replace it, and privileged code never moves into the user session.

Cargo workspace, one responsibility per crate (`sysdeckd` is created with its first real method; `sysdeck-testutil` holds the shared test helpers): `sysdeck-core` (shared models and D-Bus contracts), `sysdeck` (TUI shell), `sysdeck-panel` (the API every panel is written against), one `sysdeck-<name>` crate per panel, `sysdeck-auth` (the polkit agent of the TUI, with no screen of its own), `sysdeck-authz` (what a privileged service asks polkit before it acts, shared by every service), `sysdeckd` (service), `sysdeck-signalsd` (the service that signals processes of other users, the only one with `CAP_KILL`), `sysdeck-priorityd` (the service that changes the niceness of processes of other users, or lowers it, the only one with `CAP_SYS_NICE`), `sysdeck-audit` (what the two services write to the journal about each request, shared by both). Privileged readers (for example the nftables netlink one) live **only** in `sysdeckd`. NixOS integration (unit, D-Bus service file and policy, polkit action) ships as a separate module and is reviewed before being applied to a machine.

### Authorization

Decided 2026-11-30. Polkit is how privileged methods are authorized:

- sysdeck ships its **own polkit actions** (`org.sysdeck.*`), with `auth_admin_keep` as the default. None of them depends on `wheel` or `sudo`; who may authorize is whoever polkit lists as administrator on that system, and sysdeck defines no group of its own.
- `sysdeckd` checks every method with polkit (`CheckAuthorization`, the subject being the D-Bus caller), behind an `Authorizer` trait so tests use a fake service on a private bus. The D-Bus policy lets every local user reach the service; polkit decides, so there is no `wheel` policy.
- **A poll never prompts.** Methods take an `interactive` flag; only a deliberate user action (a key press) sets it. Periodic reads run without interaction and, when the authorization lapses, the panel falls back to what needs no privilege and says so.
- First actions: `org.sysdeck.firewall.read` and `org.sysdeck.processes.list-all`.
- **Process scope.** The TUI reads only the processes of its own uid from `/proc`, unprivileged. Every process of the machine comes from `sysdeckd` (`org.sysdeck.processes.list-all`), after authenticating. `/proc` is world-readable unless mounted with `hidepid`, so on a stock system this split limits what sysdeck offers rather than isolating anything; with `hidepid` (NixOS `security.hideProcessInformation`) it is a real boundary. `sysdeckd` does not get `CAP_SYS_PTRACE` for this: where `hidepid` is on, its unit joins the group that `hidepid` exempts.
- **Agent.** The TUI registers a text polkit agent so PAM asks for the password on the terminal. It registers for its own process (`unix-process`: pid and start time), so it does not depend on `XDG_SESSION_ID`. If the session already has an agent (a desktop one), registering fails with "already exists", the TUI does not register another and polkit uses that one. The agent lives in `sysdeck-auth` and has no screen: it sends what it needs to the shell over a channel.

### Panels

Every panel of the TUI is **its own crate** (`sysdeck-bluetooth`, `sysdeck-wifi`, `sysdeck-ethernet`, `sysdeck-vpn`, `sysdeck-audio`, `sysdeck-firewall`, `sysdeck-tasks`), so an unwanted one can be left out of the build:

- `sysdeck-panel` holds the shared API and no panel logic or D-Bus code: the `PanelView` trait, `Job`/`Outbox`/`Update` (background work reports to its panel by id, as `Box<dyn Any>`, so there is no global message enum), `Scroll`, the color `palette` and the `Placeholder` panel.
- A panel crate depends only on `sysdeck-panel` (plus `sysdeck-core`/`zbus` if it talks to D-Bus), exposes `pub fn panel() -> Box<dyn PanelView>`, keeps its own state, keys, drawing, jobs and tests, and has **its own i18n catalog** (`locales/`, `rust_i18n::i18n!` in its `lib.rs`). A test checks that en-US and es-ES have the same keys (`sysdeck_testutil::assert_same_keys`). The shell sets the locale once; `rust-i18n` shares it with every crate.
- The `sysdeck` binary is only the shell (sidebar, focus, quit, help line, event loop) and `registry.rs`. Each panel crate is an **optional dependency behind a feature of the same short name** (`firewall`, `wifi`...); `default` enables all, and the crate must keep building with `--no-default-features` and with any single feature.
- **Help.** The shell opens a modal with `?` (it is text, not a command, while a panel is taking typed text) that lists the keys of the selected panel and the shell's own. A panel lists its keys with `PanelView::shortcuts`: grouped, depending on what it is showing, and with its own translated words (`sysdeck-panel` only holds the types). The line at the bottom stays the short version, and starts with `?: help`. A panel that lists none is told so in the modal instead of leaving a hole; when adding a key to a panel, add it to its list too.
- To add a panel: create `crates/sysdeck-<name>`, add it to the workspace dependencies, make it an optional dependency plus feature of `sysdeck`, and add one `#[cfg(feature = "<name>")]` line to `registry.rs`. The shell needs no other change.

## Design

**Dashboard** layout:

- **Left**: panel with the icons of
  - Bluetooth
  - WiFi
  - Ethernet
  - VPN
  - Audio (WirePlumber and PipeWire)
  - Firewall: the active rules, **grouped by network interface**
  - Tasks and resources: a viewer of running tasks and their resource consumption (CPU, memory, I/O). Built as `sysdeck-tasks`. First phase is **per systemd unit**, using the accounting properties over D-Bus (`CPUUsageNSec`, `MemoryCurrent`, `TasksCurrent`, `IOReadBytes`...). Per-process detail (needs `/proc`) was added later, see the exceptions below. A **cgroup tree** (key `c`, decided 2026-11-30) was added too, with **no exception**: every running service, scope and slice, with its `ControlGroup` and accounting, comes from systemd over D-Bus, never from cgroupfs. The system's systemd has `system.slice`, `user.slice` and the services; the programs of the user's session live in units of the user's own systemd (`app.slice`, one scope per application), read over the session bus. The hierarchy is read from the cgroup paths (a cgroup lies inside its parent's), and a cgroup's values already include those inside it. If the session's systemd cannot be read, the tree says so and stops at the user's manager. Each process hangs from the cgroup it runs in, before the cgroups inside it: the cgroup path is the one the per-process view already reads from `/proc/<pid>/cgroup` (no new exception), the kernel's threads are left out, and `p` hides the processes. On a process, `Enter` opens its detail and `K` and `N` open the menus of signals and nicenesses, which are the process view's own, with the same decisions recorded here (the kernel first, then the services, only from the confirming key press). On a cgroup, `U` opens a menu of **actions on the whole unit** (decided 2026-11-30), with **no exception and no service of our own**: systemd's own `Manager` methods over D-Bus (`RestartUnit`, `ReloadUnit`, `StopUnit`, `FreezeUnit`, `ThawUnit` and `KillUnit` with `SIGTERM` to every process of the unit), asked of the system's systemd over the system bus, or of the user's own over the session bus for the units that live there. systemd asks polkit itself (`org.freedesktop.systemd1.manage-units`), so who may authorize is polkit's own configuration, as everywhere else; the call carries the flag that lets polkit prompt only when it comes from the key press that confirms the action, so the password prompt is never a surprise. The list is fixed, whatever interrupts something is asked to confirm, and the kind of unit is checked first: a slice is only frozen, thawed or signalled and never stopped or restarted (that would stop everything in it), a scope has no main process to restart or reload. Success means systemd took the request, not that the unit has finished changing: the tree shows it on its next reading. `L` sets a **resource limit** on a unit (decided 2026-11-30), again with no exception and no service of our own: `SetUnitProperties` over D-Bus on the same systemd, with the same polkit and key-press rules as the actions above. The set is fixed to five properties (`CPUWeight`, `IOWeight`, `MemoryMax`, `MemoryHigh`, `TasksMax`), typed in a small language (`mem 2G`, `cpu 200`, `io none`) and **validated against the range of each one before anything is sent** (weights 1 to 10000, memory at least 1 MiB, tasks at least 1; `none` takes a limit off), always asked to confirm. The change is made with `runtime=true`: it applies to the running unit and is **written nowhere**, so it is lost on reboot, and the prompt and the outcome say so. This follows the rule of the firewall: where the configuration is declarative (NixOS) a permanent limit belongs in `configuration.nix`, and sysdeck never writes a drop-in. The prompt shows what the unit is limited to now, read from the same properties. They are the process view's own list, so with only the user's processes read the others are missing until the user asks for all of them (`a`, as in the process view)
- **Right**: selecting an option shows a large **work area**.

**Integration rule:** everything goes through **D-Bus and systemd**. No external APIs or process forks.

**Documented exception (decided 2026-11-27):** the firewall rules of the NixOS `firewall.service` have no D-Bus API, so they are read **read-only over nftables netlink** with a Rust crate. No spawned `nft`/`iptables`. The code lives in `sysdeckd`, in its own module behind a trait, so the rest of the app stays D-Bus-only and the exception can be removed or replaced (for example by firewalld's D-Bus API). **Documented exception (decided 2026-11-29):** the htop-style meters of the Tasks panel (per-core CPU, memory, swap, load average, uptime) have no D-Bus or systemd source, so they are read **read-only from `/proc`** (`stat`, `meminfo`, `loadavg`, `uptime`), with no spawned process. The code is `sysdeck_core::host`, behind the `HostSource` trait, and runs in the unprivileged TUI. **Documented exception (decided 2026-11-29):** the per-process view of the Tasks panel (htop and btop style, each process also mapped to its systemd unit) is read **read-only from `/proc/<pid>`** (`stat`, `status`, `cmdline`, `cgroup`), plus `/etc/passwd` for user names, with no spawned process. The code is `sysdeck_core::host::process`, behind the `ProcessSource` trait. The unprivileged TUI reads the processes of its own user with it; the processes of the whole machine are read by `sysdeckd` (`ProcFs`, behind the `ProcessList` trait) and served over D-Bus to whoever polkit lets list them. **Documented exception (decided 2026-11-30):** the polkit agent of the TUI lets PAM check the password through polkit's own helper, because an unprivileged process cannot read `/etc/shadow`. Where systemd provides `/run/polkit/agent-helper.socket` (NixOS does) the agent only connects to that socket and spawns nothing; otherwise it spawns **only** `polkit-agent-helper-1`, the setuid helper that every polkit agent (`pkttyagent`, GNOME, KDE) uses. This happens only while answering a request polkit sent after a deliberate user action, never through a shell. The code is `SystemHelper` in `sysdeck-auth`, the only place that connects or spawns, so it can be replaced. **Documented exception (decided 2026-11-30):** sending a signal to **one process** has no D-Bus or systemd API: systemd's `KillUnit` signals the processes of a *unit*, never a single one, and many processes belong to no unit. So the TUI sends it with the kernel's `pidfd_open` and `pidfd_send_signal` (the `rustix` crate, so no `unsafe` of ours, and no spawned `kill`), only to processes its user may signal. The process is named by pid **and** start time and is signalled only if both still match, so a pid the kernel reused is never hit; process 1 is never signalled. The menu is a fixed list (`SIGTERM`, `SIGKILL`, `SIGHUP`, `SIGINT`, `SIGQUIT`, `SIGSTOP`, `SIGCONT`, `SIGUSR1`, `SIGUSR2`), one process at a time, each but `SIGCONT` asked to confirm. The code is `sysdeck_core::host::signal`. Signalling the processes of **other users** needs `CAP_KILL`, which the unprivileged TUI must not hold and `sysdeckd` must not gain: it is done by a **third service, `sysdeck-signalsd`** (`org.sysdeck.Signals1`), with a user of its own (`sysdeck-signals`) and `CAP_KILL` as its only capability, no network, inside the same hardened sandbox. Why a service of its own: `CAP_KILL` can signal any process but reads no memory and executes nothing, so the risk is limited to sending a fixed set of signals; keeping it apart means a flaw in `sysdeckd` (which parses netlink and `/proc`) cannot be used to kill processes. Mitigations: the action `org.sysdeck.processes.signal` uses `auth_admin` (the password every time, never `_keep`); the signal must be one of the fixed list; the target is matched by pid and start time; process 1 and the service itself are never signalled; every request, refused ones included, is written to the journal with the caller's uid. The TUI asks it only after the kernel refuses a signal with `EPERM`, and only from the key press that confirms the signal, so the password prompt is never a surprise. **Documented exception (decided 2026-11-30):** changing the **niceness of one process** has no D-Bus or systemd API either: systemd's `Nice=` (`SetUnitProperties`) belongs to a *unit*, never to a single process. So the TUI calls the kernel's `setpriority` (the `rustix` crate, so no `unsafe` of ours, and no spawned `renice`), only on processes its user may change. The process is named by pid **and** start time and is changed only if both still match; `setpriority` has no descriptor form, so a pid reused between the check and the call could still be hit, which costs a changed niceness that the user sees and can change back. The menu is a fixed list (-20, -15, -10, -5, 0, 5, 10, 15, 19), one process at a time; the values below 0 are asked to confirm. The process list shows each niceness (`NI`), read from `/proc/<pid>/stat`. The code is `sysdeck_core::host::priority`. Without privileges the kernel only lets a user raise the niceness of their own processes (`EPERM`/`EACCES` otherwise); lowering it, or changing the processes of other users, needs `CAP_SYS_NICE`, which the unprivileged TUI must not hold and neither `sysdeckd` nor `sysdeck-signalsd` may gain. It is a **fourth service, `sysdeck-priorityd`** (`org.sysdeck.Priority1`, decided 2026-11-30), built like `sysdeck-signalsd`: a user of its own (`sysdeck-priority`) and `CAP_SYS_NICE` as its only capability, no network, the same hardened sandbox (`RestrictRealtime` stays on: it only calls `setpriority`, never the scheduler). Why a service of its own: `CAP_SYS_NICE` also allows realtime scheduling and CPU affinity, so it must be held by a program that does nothing else, and a flaw in `sysdeckd` or `sysdeck-signalsd` must not reach it. Mitigations: the action `org.sysdeck.processes.set-priority` uses `auth_admin` (the password every time, never `_keep`); the niceness must be one of the fixed list of the menu, so a caller cannot ask for a value the TUI would not offer, and it is checked before polkit is asked; the target is matched by pid and start time; every request, refused ones included, is written to the journal with the caller's uid (through `sysdeck-audit`). The TUI asks it only after the kernel refuses a change with `EPERM` or `EACCES`, and only from the key press that confirms it, so the password prompt is never a surprise. I/O priority (`ioprio_set`) has no safe wrapper in `rustix` and is left out for now.

**Documented exception (decided 2026-11-30):** the machine's **pressure stall information** (PSI: how much of the last ten seconds work was stuck waiting for the CPU, memory or the disk) has no D-Bus or systemd source, so it is read **read-only from `/proc/pressure/{cpu,memory,io}`**, with no spawned process, as a line of the htop-style meters (the 10 second averages of `some`, and of `full` where the kernel gives it). The code is in `sysdeck_core::host`, behind the `HostSource` trait with the other meters, in the unprivileged TUI. A kernel without PSI (built without it, or `psi=0`) has no such files or refuses to read them: that is not an error, the line is left out; a file that is there and cannot be understood is one. Per-cgroup pressure lives in cgroupfs, which sysdeck does not read, so it is not shown. The **trend** of each cgroup in the tree (its CPU over the last eight minutes) and the **proximity of its memory to its limit** need no new source: the first is kept by the TUI from the readings it already takes, the second compares the memory with the limits read over D-Bus.

Any other exception needs the same explicit decision recorded here.

## Rendering

- Rendering is **GPU**-accelerated, so GPU terminals such as **Ghostty, Kitty, Alacritty**… are taken into account.

## Roadmap

- Now: design and build the **console** (TUI).
- Next: the other panels (Bluetooth, WiFi, Ethernet, VPN, Audio), then firewall management. The tasks panel exists (per systemd unit); per-process detail is read from `/proc` (see Design); polkit authorization comes first (see Architecture, Authorization), then signalling processes, changing their niceness and a cgroup tree in the tasks panel (all three exist now), each with its own decision recorded here.
- **Firewall management** (later, a submenu of the Firewall panel). It must respect how the distribution manages the firewall: on **NixOS** the firewall is declarative, so the panel only points the user to `configuration.nix` or their flake and does not change rules; on imperative distributions (Ubuntu, Fedora, AlmaLinux...) the rules can be managed from sysdeck.
- **Authorization** (decided 2026-11-30, see Architecture, Authorization): privileged methods must not depend on membership of `wheel` or `sudo`, which are distribution conventions.
- Future: a **desktop terminal** (Wayland session, wlroots…). Later; not in current scope.

## Workflow

- All changes go through a **PR** to the repository.
- There is a **versioning** system.

## Tests

Mandatory:

- Unit
- Integration
- Mutation
- Types

## Development environment

- **devenv** (NixOS).
