# NixOS module audit

Written 2026-12-18. What the workspace builds and expects, against what `nix/` installs, enables and exposes. The rule from here on is in `packaging.md`: "Every new binary, unit or option comes with its Nix part". **Status words:** *yes* (the module has it), *partly* (it has it but something is missing), *no*, *n/a on NixOS* (by design, see "Not on NixOS"). The column "PR" names the change of the `nixos-module` series that closes the gap.

Nothing here was run on a real machine. The module was **evaluated** (`nixos` evaluation of the options and of the `config` values); the VM tests of `nix/tests/` have never been run by whoever wrote them down here, except as the file for each says.

## 1. Binaries (38)

| Binary (crate) | Package today | Module option today | Missing | PR |
| --- | --- | --- | --- | --- |
| `sysdeck` | `package.nix` | `programs.sysdeck.enable` | one feature per panel cannot be left out of the build | modules |
| `sysdeckd`, `sysdeck-signalsd`, `sysdeck-priorityd`, `sysdeck-powerd`, `sysdeck-fand`, `sysdeck-gpud` | `package.nix` | `services.sysdeckd.*.enable` | always built even when off | modules |
| `sysdeck-zfsd`, `sysdeck-zfs-run` | `package.nix` | `services.sysdeckd.zfs.enable` | always built even when off | modules |
| `sysdeck-backupd`, `sysdeck-backup-cycle`, `sysdeck-backup-run` (and the probe of the VM test, which no unit runs) | `package.nix` | `services.sysdeckd.backups.enable`, built only when on (`components.nix`) | none | backups |
| `sysdeck-backup-guest-run` (the unit that freezes the libvirt guests around a snapshot) | `package.nix` | `services.sysdeckd.backups.quiesce.domains`, built only when there is a machine to freeze (`components.nix`) | none | backups |
| `sysdeck-sysctld` | no | no | package, unit, bus files, user, tmpfiles | services |
| `sysdeck-logindd` | no | no | package, unit, bus files, user, tmpfiles | services |
| `sysdeck-ufwd`, `sysdeck-ufw-run` | no | no | n/a on NixOS (no ufw module in nixpkgs, firewall is `networking.firewall`) | not on NixOS |
| `sysdeck-repod`, `sysdeck-groupd`, `sysdeck-netd`, `sysdeck-selinuxd` | no | no | n/a on NixOS (they edit files that NixOS generates) | not on NixOS |
| `sysdeck-sessiond` | `package.nix` | `wm.session.enable` (unit: the template of `packaging/user`, filled in by `wm-session.nix`) | only with the session | keep |
| `sysdeck-keyringd` | `package.nix` | `programs.sysdeck.keyring.enable` | Secret Service switch, always built | modules, keyring |
| `sysdeck-owners-probe` (the helper outside Landlock that tells the callers of `sysdeck-keyringd` and `sysdeck-clipboardd`; `keyring.md`, "The probe") | `package.nix` (`sysdeck-owners`, next to the daemons: they start it from their own folder) | built with `keyring.enable`, `clipboard.enable` or `printing.enable` | none | keyring, clipboard |
| `sysdeck-keyring-prompt`, `sysdeck-keyring-search`, `sysdeck-clipboard-search`, `sysdeck-printing-jobs` | `keyring-prompt-package.nix` | installed with `keyring.enable` (`sysdeck-printing-jobs` with `printing.enable`) | `clipboard-search` is installed with the keyring, not with the clipboard | clipboard |
| `sysdeck-clipboardd` | `package.nix` | none of its own: the unit comes with `wm.session.enable` | `programs.sysdeck.clipboard.enable` | clipboard |
| `sysdeck-printingd` (user unit of `packaging/user/`, `printing.md`) | `package.nix` | `programs.sysdeck.printing.enable` (`printing-module.nix` writes the unit; any graphical session starts it, `WantedBy=graphical-session.target`, since it needs no compositor of sysdeck) | none of its own | printing; `nix/tests/printingd.nix` |
| `sysdeck-backup-watch` (user unit of `packaging/user/`, `backups.md` "State and alarms") | `package.nix` | `services.sysdeckd.backups.watch.enable`, on with the backups (`backups-module.nix` writes the unit; any graphical session starts it, `WantedBy=graphical-session.target`) | none of its own | the backups; `nix/tests/options-eval.nix` |
| `sysdeck-clipboard` | `clipboard-package.nix` | `wm.clipboardPackage` | none | |
| `sysdeck-window` | `window.nix` | `programs.sysdeck.window.enable` | none | |
| `sysdeck-wm` | `wm-package.nix` | `programs.sysdeck.wm.enable` | `--check` of its files is not run | settings |
| `sysdeck-bar`, `sysdeck-lock`, `sysdeck-notifyd`, `sysdeck-polkit`, `sysdeck-shot`, `sysdeck-record`, `xdg-desktop-portal-sysdeck` | one package each | `wm.<name>Package` | none (the packages are options, not switches: see "Switches") | |
| `sysdeck-entryd`, `sysdeck-entry-worker`, `sysdeck-session-exec`, `sysdeck-keyring-login`, `sysdeck-greeter` | `login-package.nix` | `programs.sysdeck.login.enable` | none | |

## 2. Units, bus files, policy, users

| Item | Where in the repo | In the module | Missing |
| --- | --- | --- | --- |
| System units of `sysdeckd`, signals, priority, power, fan, gpu | `packaging/systemd/*.in` | yes, **written again in Nix** in `module.nix`, not generated from the templates | drift risk: the hardening lists differ (the Nix `sandbox` has no `ProtectKernelLogs`, `ProtectClock`, `ProtectHostname`, `ProtectProc`, `RestrictSUIDSGID`, `SystemCallFilter`; the templates do) |
| System units of zfsd and the six `zfs-run` classes | `packaging/systemd` | yes, generated from the templates (`zfs-module.nix`) | none |
| System units of `sysdeck-backupd`, of a run and of the two classes of the system backups, and their three sockets | `packaging/systemd` | yes, generated from the templates (`backups-module.nix`), checked line for line by `nix/tests/backups-eval.nix`; the list of volumes is **copied** to `/etc/sysdeck/backup-volumes` (the class does not follow a link) | none |
| System unit that freezes the libvirt guests (`sysdeck-backup-guest-run@.service`), its socket `sysdeck-backup-guest-run.socket`, its user `sysdeck-backup-guest`, its folder `/run/sysdeck-backup-guest` and its polkit rule (`org.libvirt.unix.manage`, and `org.libvirt.api.domain.fs-freeze` only for the machines of the profile) | `packaging/systemd`, `packaging/polkit-rules.js` | yes, only with `services.sysdeckd.backups.quiesce.domains` (`backups-module.nix`: unit and socket from the templates, a user without the group of libvirt, the tmpfiles rule, the polkit rule narrowed to the uuids of the profile, and `/etc/sysdeck/backup-guests`); it asks for `programs.sysdeck.machines.systemConnection.enable` | none |
| `sysdeck-sysctld`, `sysdeck-logindd` units | `packaging/systemd` | no | services PR |
| D-Bus policy and activation file of the services | `packaging/dbus/*.in` | yes for those above | sysctld, logindd |
| System users (`sysusers.conf`) | `packaging/sysusers.conf` | yes (`users.users`) for those above | sysctld, logindd |
| tmpfiles | `packaging/tmpfiles.conf` | no (`sysctl.d` and `logind.conf.d` files) | services PR |
| The grants of the six services that write files of the system and the tool that gives them (`sysdeck-grant`, since 2026-12-28) | `packaging/grants/*.conf`, `crates/sysdeck-grant` | no, on purpose: on NixOS each service is an option, and the module writes the tmpfiles rules of a service when its option is on (`small-services-module.nix`), so nothing is given that was not asked for and there is nothing for a tool to give. `nix/tests/grants.nix` tries the packaged path in a machine | none |
| udev rules and the five `*-permissions` scripts | `packaging/udev.rules.in`, `packaging/libexec` | yes, written again in Nix | none |
| Polkit actions | `data/polkit/org.sysdeck.policy` | yes | none |
| Polkit rules | `packaging/polkit-rules.js` | no (it is for `sysdeck-net`, not on NixOS) | none |
| User units `sysdeck-keyringd`, bus files `org.sysdeck.Keyring1`, `KeyringPrompt1` | `packaging/user` | yes (`keyring-module.nix`) | none |
| Secret Service switch | `packaging/user/sysdeck-keyringd-secret-service.conf` | no | `programs.sysdeck.keyring.secretService.enable` |
| User unit `sysdeck-clipboardd` | `packaging/user` | partly (inside `wm-session.nix`, `Wants=` of the session target) | own option, outside the session |
| User unit `sysdeck-wm-sessiond` | `packaging/user` (since 2026-12-23; the minutes of the lock in a drop-in `lock-minutes.conf`) | yes | none |
| User unit `sysdeck-wm-session.target` | none (made in `wm-session.nix`: it is a target, with nothing to harden) | yes | none |
| Login manager units, PAM, SELinux and AppArmor | `packaging/login` | yes (`login-module.nix`, NixOS has no SELinux or AppArmor profile of ours) | none |
| `/etc/sysdeck/wm-policy.conf` (policy of the administrator, `compositor.md`) | doc only | no | `programs.sysdeck.wm.policy` |
| `data/portal/sysdeck.portal`, `sysdeck-portals.conf` | `data/portal` | yes (`xdg.portal`) | none |
| `data/desktop/*.desktop` | `data/desktop` | yes (`window.nix`) | none |
| Font | `data/fonts` | yes (`programs.sysdeck.font`) | none |
| Hardening in the user units | Landlock inside the program (`sysdeck-confine`) | the unit is the packaging file | Landlock needs kernel 5.13+ with `CONFIG_SECURITY_LANDLOCK` and `lsm=landlock`; every kernel of NixOS 25.11 has it, so the module adds no check |

## 3. Programs and services the code spawns or expects

| Program or service | Used by | Module today | Missing |
| --- | --- | --- | --- |
| `ffmpeg`, `ffprobe` | `sysdeck-record`, thumbnails | in `record-package.nix` | none |
| `xwayland-satellite` | `sysdeck-wm` | yes (`wm.xwayland`); confined with Landlock if `wm.xwayland.confine.enable` (off by default, `sysdeck-xwayland-confine`, `docs/design/xwayland-confine.md`) | none |
| `pipewire`, `pw-link`, `pw-dump` | audio, noise cancelling | yes (noise cancel needs the user's PipeWire) | none |
| NetworkManager | Wi-Fi, Ethernet, VPN, Mobile, Virtual | no, left to the user | documented, not forced |
| ModemManager, UDisks2, PackageKit, fwupd, bluez, UPower, firewalld, systemd-networkd, resolved, logind | their panels | upower only (session) | documented, not forced: a panel without its service shows that it is missing |
| `podman` / `docker` sockets | Containers | no | documented |
| `ssh-agent` | SSH keys | no | documented |
| CUPS, `cups-pk-helper`, avahi | printing (`printing.md`, `sysdeck-ipp`; the discovery of network printers reads `org.freedesktop.Avahi` on the system bus, read-only, and never starts it) | no | `programs.sysdeck.printing.enable`; avahi by `printing.discovery.enable` (on). Without avahi the panel still lists USB printers and says that the network is not searched. USB needs only `/sys` and `/run/udev`, nothing to install |
| libvirt, `libvirt-dbus`, `virt-viewer`, swtpm, OVMF, qemu | machines (`machines.md`, designed) | no | `programs.sysdeck.machines.enable`, off; `machines.systemConnection.enable` (polkit access driver, open socket for the client of `qemu:///system`), off |
| `zfs`, `zpool` | zfsd | `boot.supportedFilesystems` is the user's | documented in the option |
| `lvs`, `vgs`, `lvcreate`, `lvchange`, `lvremove`, `blkid`, `mount`, `umount` | the two classes of the system backups (`backups.md`) | yes: `services.sysdeckd.backups.toolsPackage`, a folder of links to exactly those programs (the classes look in one folder, never in `PATH`) | none |
| MIME (`mimeapps.list`) | `sysdeck-mime`, `sysdeck-mimeapps` | nothing needed (the user's own file) | only the panel feature |

## 4. Configuration

| Parameter | Parsed by | In the module today | PR |
| --- | --- | --- | --- |
| `config.toml` keys: `profile`, `ascii_icons`, `folded`, `disabled`, `auto_power`, `power_profiles`, `pinned_apps`, `favorite_apps`, `app_gpu`, `session_power`, `bar_tray`, `bar_indicators`, `terminal`, `clipboard`, `wallpaper` | `sysdeck_core::config` (bounded, 16 KiB) | no | settings |
| `wm.conf` (`bind`, `unbind`, `keyboard`, `touchpad`, `mouse`, `exec`) | `sysdeck-wm` (`--check`) | no | settings |
| `wm-rules.conf` | `sysdeck-wm` (`--check`) | no | settings |
| `wm-policy.conf` | `sysdeck-wm` (`--check`) | no | settings |
| Environment of the wm (`SYSDECK_WM_*`, `XKB_*`, cursor) | `wm-module.nix` | yes | none |
| `SYSDECK_KEYRING_IDLE_MINUTES`, `SYSDECK_KEYRING_SECRET_SERVICE` | keyringd | no | keyring |
| `SYSDECK_SESSIOND_LOCK_MINUTES` | sessiond | yes (`wm.session.lockMinutes`) | none |

**Where the file goes.** `sysdeck_core::config::Store::of_user` reads `/etc/sysdeck/config.toml` as a read-only default under `$XDG_CONFIG_HOME/sysdeck/config.toml` or `~/.config/sysdeck/config.toml` (decided 2026-12-18, `docs/design/config.md`); the Settings panel writes only the user file. The module does not write into homes: it renders `config.toml` to `/etc/sysdeck/` (`environment.etc`) and nobody has to link it. `wm.conf` and `wm-rules.conf` have no system-wide fallback in `sysdeck-wm` and are still rendered there for the user to link or copy. Questions in section 7.

## 5. Switches (what the user may leave out)

| What | Today | After |
| --- | --- | --- |
| Panels of the TUI (38 cargo features: `default` has all) | all compiled in | `programs.sysdeck.modules.<panel>` (typed bool each, default true) builds `--no-default-features --features` |
| Services | built always, started only when enabled | the package is built from the crates of the enabled services only |
| Crates without a feature | `sysdeck-window`, `sysdeck-wm`, the bar, lock, notifyd, polkit, shot, record, portal: each is its own package and option | no gap |
| Gaps found | **a panel without a feature:** none. **A binary without a switch:** `sysdeck-clipboardd` (only with the session) | clipboard PR |

The panels that do **not** have their own crate feature in a dependency crate (`sysdeck-bluetooth`, `ethernet`, `security`, `sensors`, `volumes`, `vpn`, `wifi`, `authz` have a `[features]` of their own: inside the panel, not a switch of the shell) are listed so nobody confuses the two.

## 6. Not on NixOS (by design, to be confirmed)

`sysdeck-repod` (repositories of dnf and apt), `sysdeck-groupd` (`/etc/group` is generated by NixOS: `users.groups`), `sysdeck-netd` (netplan), `sysdeck-selinuxd` (NixOS has no SELinux), `sysdeck-ufwd` (no ufw module). Each edits a file that NixOS regenerates or manages through its own option; a change made by hand would be undone by the next switch. The panel works read-only there, as it does with a service that is missing.

## 7. Questions for the user

1. **A system-wide default for `config.toml`:** the Rust code has none (see section 4). Options: (a) the module installs `/etc/sysdeck/config.toml` and each user links it (chosen for now, nothing in the home); (b) add a fallback to `Store::of_user` (read `/etc/sysdeck/config.toml` when the user's file is missing; the panel writes the user's file and the defaults stay as the base); (c) a home-manager module. (b) is a change of Rust and not done here.
2. **A check of the rendered `config.toml` by the real parser:** there is no command that loads a file (as `sysdeck-wm --check` does for `wm.conf`). The module mirrors the bounds in its option types and assertions, and the `wm` files are checked with `sysdeck-wm --check` at build time. A `sysdeck --check-config FILE` would close the gap (Rust, not done here).
3. Whether the services of section 6 should exist on NixOS in a read-only form.
4. `module.nix` was 554 lines when this audit began (the size limit is 300); it is split in the series, the hardening lists of the Nix services differ from the templates (section 2): generate them from `packaging/systemd` as `zfs-module.nix` does, or keep the Nix text?

### Decisions of the user (2026-12-18), answering the questions above

1. **Decided (b):** `Store::of_user` reads `/etc/sysdeck/config.toml` as a read-only default under the user's file (`docs/design/config.md`). The module renders it there; nobody links it, and the Settings panel writes only the user's file.
2. **Decided:** `sysdeck --check-config FILE` exists, and the module runs it on the rendered `config.toml` at build time, so a value the real parser would drop fails the build (`programs.sysdeck.settings.check`).
3. **Decided: on purpose, the module does not provide `sysdeck-repod`, `sysdeck-groupd`, `sysdeck-netd` and `sysdeck-selinuxd`** (nor `sysdeck-ufwd`): no option, unit or package of them in `nix/`. Each edits what NixOS generates or has no module for; their panels are read-only there.
4. **Decided:** the units of the older services are generated from `packaging/systemd` as the newer ones, so the hardening comes from one place.
5. **Decided:** `programs.sysdeck.machines.anyUserMayCall` stays off by default and may be turned on.

## 8. Status after the series (2026-12-18)

Closed: the switches (`programs.sysdeck.modules.<panel>`, `components.nix`, a package that compiles
only what is on), `programs.sysdeck.settings` (`config.toml`, `wm.conf`, `wm-rules.conf`,
`wm-policy.conf`; rendered to `/etc/sysdeck/`), `programs.sysdeck.clipboard.enable` (unit, search
box, `Wants=` of the session), `keyring.secretService.enable` and `keyring.idleMinutes`,
`services.sysdeckd.sysctl.enable` and `.logind.enable` (units generated from the templates of
`packaging/`, tmpfiles, users), `programs.sysdeck.printing.enable` (CUPS, `cups-pk-helper`, Avahi),
`programs.sysdeck.machines.enable` (libvirt, `libvirt-dbus`, viewer, optional swtpm; designed, the
panel is not built), and `module.nix` split into `service-lib.nix` and `hardware-module.nix`.

Closed on 2026-12-18: the hardening of the older Nix services (power, fans, gpu, signals, priority,
sysdeckd) is no longer written in Nix. Their units are the templates of `packaging/systemd`, as the newer
ones (`service-lib.nix`), and `nix/tests/units-eval.nix` shows it.

**The exposure of every unit is watched (2026-12-23).** `nix/tests/units-security.nix` runs `systemd-analyze security --offline` on every template of `packaging/systemd`, `packaging/user` and `packaging/login/units`, and fails when a unit scores over the threshold written in the test for it. The thresholds are whole numbers in tenths (`--threshold` takes no decimals: `37` is 3.7), the score measured that day plus 0.2, and a change that hardens a unit lowers its own. A template with no threshold, or a threshold for what is not shipped, fails too, so a new unit cannot go unwatched; the two files of D-Bus activation of the keyring are not units and are left out by name. **The scorer needs a `/run`** (it starts a manager of its own: "Failed to create directory '/run/systemd/'"), which the sandbox of `nix build` does not have, so it runs inside `bubblewrap` with one in memory; that needs user namespaces in the sandbox, and where there are none the test fails with a message and never skips. Scores measured offline, which are not the ones of the panel (its own scale, `services.md`): the services of the system 0.4 to 4.2 (`sysdeckd` 3.5; `fand`, `gpud` and `powerd` 0.8 since 2026-12-23 too, with the same block and `PrivateNetwork=` (they only write files of `/sys`, over a bus that is a socket in the file system, and `AF_NETLINK` was never allowed to them; the virtual machine has no fan, card or profile, so it shows that each answers under the filter and the real writes are for a real machine to show); `priorityd` and `signalsd` 0.8 since 2026-12-23, when they got the rest of the sandbox, the filter of system calls with `EPERM` and `PrivateNetwork=`, but not `ProtectProc=`, as they read `/proc/<pid>/stat` of processes of other users to check the pid; `services.nix` renices and signals a process of another user for real under it), the units of the user 5.6 (`sysdeck-finder-scan` 2.7 and `sysdeck-wm-sessiond` 3.1 since 2026-12-24, when they took `ProtectSystem=strict`, `ProtectHome=read-only`, `PrivateTmp`, `PrivateDevices`, `ProtectKernel*`, `ProtectControlGroups`, `ProtectClock`, `ProtectHostname` and `ProtectProc=invisible`, and the Finder also `PrivateNetwork` and a `StateDirectory=` for its one writable folder: they tell nobody by `/proc/<pid>/exe`, which is the only thing a user namespace breaks; `nix/tests/user-units-namespaces.nix` runs the Finder pass under them and shows the closing is real, and `wm-session.nix` keeps the session service alive in its own mount namespace and reads its journal: the first run passed with the journal saying "the compositor was not asked to dim: Read-only file system" (the service writes one file, the request to dim, in `$XDG_RUNTIME_DIR/sysdeck-wm`), so the unit has `ReadWritePaths=-%t/sysdeck-wm` and the test fails on that line; `sysdeck-clipboardd` 3.1 since the probe that reads `/proc` became a unit of its own, `sysdeck-owners-clipboardd@` (5.6: it cannot take the namespace options, it has to read `/proc/<pid>/exe`; `keyring.md`, "The probe as a unit of the user manager"); `keyringd` and `printingd` stay at 5.6 until the pilot is judged; `backup-watch` has not been looked at yet), `sysdeck-greeter` 8.8 (3.8 since its first step of hardening, `login.md`: the test scores the template and the unit that `login-module.nix` makes for NixOS, and fails if the lines of their sandbox differ) and `sysdeck-entryd` 9.4 (a documented exception, `login.md`). `sysdeck-wm-sessiond` joined on the same day, when its unit moved from `wm-session.nix` to a template with the block of the other user units (9.0 to 5.6 offline, and to 3.1 once the namespace options were tried on a virtual machine, see above). **Not covered:** the units written in Nix and not in `packaging` (`login-module.nix`), which come in when they move to a template; and what is only seen with the service alive (the access control).

Still open: no VM test has been run on a real machine for the units (the tests of `nix/tests/` need the
virtual machine of the build host; `settings-eval.nix`, `options-eval.nix` and `units-eval.nix` are
evaluations only).

## 9. What the first VM test found (2026-12-18)

`nix/tests/printing-machines.nix` is the first test of `nix/tests/` that was run (it needs no program of
sysdeck, only the module), and it passes. Two things it found, both fixed or recorded:

- **`libvirt-dbus` needs a user in the user database.** Its D-Bus policy and activation file name
  `libvirtdbus`, which its unit makes with `DynamicUser=`; `dbus-broker` rejects both ("Invalid user-name")
  and the service is not activatable. The module declares a static user of that name, which the unit then uses.
- **The action ids of `cups-pk-helper` 0.2.6 are not the ones of `printing.md`** (written from memory there):
  the policy has `printeraddremove`, `printer-local-edit`, `printer-remote-edit`, `printer-enable`,
  `printer-set-default`, `class-edit`, `job-edit`, `job-not-owned-edit`, `server-settings`, `all-edit` and
  `devices-get`, and no `printer-add`, `printer-edit` or `printer-remove`. `printing.md` should be corrected
  before the panel asks polkit for them.

## 10. What the real builds and VM tests found (2026-12-18, second run)

Run on this machine with KVM, built for real with `nix-build` (the package compiles in about 6 minutes
for the services and the dashboard). **Passed:** `units-eval.nix`, `settings-eval.nix`, `options-eval.nix`
(evaluations); `settings-build.nix` (the package builds, `sysdeck --check-config` says `ok` on the rendered
file and refuses five bad ones); `wm-files-build.nix` (`sysdeck-wm` builds from the fork, `sysdeck-wm --check`
says `fine` on the three rendered files); `machines-any-user.nix`; `services.nix` (eight services activated by
the bus under the templates' hardening, sysctld and logindd written through polkit); and the old VM tests
`printing-machines.nix`, `volumes.nix` (with freshly built programs), `wm.nix`, `wm-cards.nix`, `wm-idle.nix`,
`wm-indicators.nix`, `wm-monitors.nix`, `wm-capture.nix`, `wm-session.nix`, `lock.nix` and `login.nix` (all
built from the workspace by `nix-build`). **Failed, and they are findings:** `keyring.nix`, `keyring-prompt.nix`,
`keyring-nm.nix`, `keyring-secrets.nix` (old) and `session-units.nix` (new), all for the same reason (first item).

- **The user units of the keyring and the clipboard do not start with this systemd (262.2):**
  `sysdeck-keyringd.service: Failed to drop capabilities: Operation not permitted`, status `218/CAPABILITIES`.
  The user manager is not root and has no `CAP_SETPCAP`, so `CapabilityBoundingSet=` of `packaging/user/*.service.in`
  cannot be applied. Putting `CapabilityBoundingSet=~` in a drop-in lets the unit start (the experiment that found
  it), so the cause is that line, and `AmbientCapabilities=` with it. An unprivileged process has no effective
  capability anyway and `NoNewPrivileges=` stops it from getting one, so removing both lines from the user units
  costs nothing, but it is a change of hardening that is the user's to decide: **not done here.**
- **`machines.anyUserMayCall` did not do what its description said.** libvirtd's access driver is `none` by default,
  so with the bus open to every local user, `alice` defined a machine with no authorization at all. The module now sets
  `access_drivers = [ "polkit" ]` with it, and the test shows reads allowed and changes refused. Second finding,
  not fixable in the module: `libvirt-dbus` 1.4.1 does not pass the caller to libvirt, so polkit judges its service
  account `libvirtdbus`: a rule for `alice` does nothing, and a rule for `libvirtdbus` lets every local user in.
  "polkit decides who" (`machines.md`) is therefore not true through `libvirt-dbus` today; it needs a decision
  (a user-level policy of our own in front of it, or the group `libvirtd` as the only gate).
- **`services.sysdeckd.sysctl.enable` and `.logind.enable` made the system fail to evaluate** (a colon in the
  description of their users, which NixOS refuses). `options-eval.nix` did not see it because it never looks at
  the users; fixed.
- **`clipboard.enable` could not be built:** `sysdeck-clipboardd` needs `pkg-config` and `libxkbcommon` and
  `package.nix` had neither (the window package had them). Fixed.
- **`keyring-secrets.nix` had a syntax error** (two statements on one line), so it could not have run; fixed.
- (fixed 2026-12-20, see `backups.md`, "Clean-up of the debt") `sysdeck-sysctld` and `sysdeck-logindd` said `for pid 0 (?)` in the journal line of each request: the process of
  the caller is not named. It is in the audit of the services, not in the module.

### Decisions of the user (2026-12-18), on the findings of the VM tests

- **Decided:** `CapabilityBoundingSet=` and `AmbientCapabilities=` are removed from `packaging/user/*.service.in` (see `packaging.md`, "User units set no capability bounding"). `session-units.nix` now checks `CapEff` is 0 and `NoNewPrivs` is 1, no longer `CapBnd`.
- **Decided:** `machines.anyUserMayCall` stays **off** by default; the gate is the group `libvirtd` alone. `libvirt-dbus` 1.4.1 does not pass the caller to libvirt, so polkit judges the account `libvirtdbus` and per-user polkit rules do not work through it. Turning the option on lets every local user in at the polkit level of that account.
- **Open question (not in `nix/` or `packaging/`):** the `for pid 0 (?)` in the request lines of `sysdeck-sysctld` and `sysdeck-logindd` comes from the Rust side (`sysdeck-audit` / the subject given to it), so it is left to the agents that own the crates.
- **Found by running the four keyring VM tests after that change (2026-12-18), in the Rust code, not fixed here:** with the units starting, `sysdeck-keyringd` refuses every owner-only call with "the program could not be told" because `readlink /proc/<pid>/exe` of the caller fails with `EPERM`. The cause is its own Landlock confinement (`sysdeck-confine`): the Landlock hook on `ptrace_may_access` applies to read-mode accesses too, so a confined process cannot read `/proc/<pid>/exe` of a process outside its domain (a build without the `confine` call passed that step: proved in the VM). `docs/design/keyring.md` says the contrary ("Landlock needs no namespace, so `/proc/<pid>/exe` of the others stays readable"); the same holds for `sysdeck-clipboardd`. Second, with Landlock off, `sysdeck-keyring-login` is still refused, probably because the helper makes itself non-dumpable. With Landlock off, `keyring-nm.nix` passes. `keyring-secrets.nix` asserted `NotOwner` in the output of `busctl`, which prints the message only; it now looks for "is not a program of sysdeck".
- **Fixed (2026-12-18)** in the Rust code: the daemons keep Landlock on and a **probe** outside the domain tells their callers (`keyring.md`, "The probe"); the programs that make their memory private are told first (`keyring.md`, "The owners that keep their memory private"). The VM tests run with the real confined daemons: `keyring.nix`, `keyring-prompt.nix`, `keyring-nm.nix` and `keyring-secrets.nix` pass with Landlock on in the kernel (the last one after the Secret Service got its own probe for the program, `keyring.md`, "The probe also tells the programs of the Secret Service").
- **Added (2026-12-31, part 5 of N-01, `keyring.md`, "The door"):** `programs.sysdeck.ptraceAdminOnly.enable` (`nix/ptrace-module.nix`, **off** by default) sets `kernel.yama.ptrace_scope = 2`. It is a policy of the whole machine: it costs the user `gdb`, `strace` and the crash handlers that trace their own program. `nix/tests/ptrace-scope.nix` checks it on a real kernel, on and off.
