# Packaging

Decision records moved out of `AGENTS.md` unchanged (NixOS module and packaging/ (RPM, deb, Arch)). Read this before changing the area; the rules in `AGENTS.md` still apply.

## Packaging

Decided 2026-12-03. sysdeck is installed in two ways that must stay equal: on NixOS by `nix/module.nix`, and everywhere else by **`packaging/`**, whose `Makefile` installs the programs and what the services need (users in `sysusers.d`, D-Bus policy and activation files, systemd units with their sandbox and capabilities, udev rules and the scripts that give each service's group write access to the few `/sys` files it sets, and the polkit actions) and which the **RPM** (`packaging/rpm/sysdeck.spec`, tried on AlmaLinux), the **.deb** (`packaging/deb/make-deb.sh`, or `docker-deb.sh` to build it in a Debian or Ubuntu container) and the **Arch package** (`packaging/arch/PKGBUILD`, services in `/usr/lib/sysdeck`; not tried on Arch yet) also run. The services are installed **not enabled**: D-Bus starts each on its first call. The RPM builds **offline** from two tarballs made by `packaging/rpm/make-sources.sh` (`git archive` and `cargo vendor`; `vendor/` is `rustables`, patched by us, and is not part of the second). **A change to a unit, a capability, a udev rule or a bus name is made in both places.** A policy of SELinux for the services is not here yet: they run as `unconfined_service_t`.

**The icons are a font of our own** (decided 2026-12-12; see `icon-font.md`): `sysdeck-icons.ttf`, under the OFL, drawn by us at the Nerd Font code points. NixOS installs it by default (`programs.sysdeck.font`), and the RPM, deb and Arch packages put it in `/usr/share/fonts/sysdeck-icons/`.

**The font is an option** (decided 2026-12-12): `programs.sysdeck.font` is a list of packages and defaults to our own font; any Nerd Font can be put there, or `[ ]` for none. A Nerd Font brings the licenses of its icon sets (its patcher is MIT, its patched fonts OFL 1.1, and each icon set its own, itemized in its `license-audit.md`); ours brings none but the OFL.

## Every new binary, unit or option comes with its Nix part

Decided 2026-12-18 (`nixos-module-audit.md` found the module behind the workspace in many places). A change that adds or changes any of the following is not done until the NixOS module has its part, in the same PR or in one that is named in it:

- [ ] **A binary** (`[[bin]]` or `src/main.rs`): in a package of `nix/` (`package.nix` takes the crates it builds from the enabled options; a graphical program has a package of its own) and behind an `enable` option, off unless the user asked, so nothing is built, installed or started without it.
- [ ] **A panel** (a feature of `crates/sysdeck`): its name in `nix/modules.nix`, so `programs.sysdeck.modules.<name>` can leave it out.
- [ ] **A unit, bus name, policy, udev rule, tmpfiles line or user** (`packaging/`): generated in Nix from the same template (`@LIBEXECDIR@`, `@BINDIR@`, `@BUS@`, `@USER@`), never written a second time with other hardening.
- [ ] **A polkit action:** in `data/polkit/org.sysdeck.policy` (the module installs that file).
- [ ] **A program or service the code spawns or talks to:** the option that turns the feature on enables it (`services.printing`, `virtualisation.libvirtd`...), and only then.
- [ ] **A key of `config.toml`, `wm.conf`, `wm-rules.conf` or `wm-policy.conf`:** a typed option in `nix/settings/` with the bounds of the Rust code, and a line in the test of the rendered file.
- [ ] **A test:** a VM test in `nix/tests/` when it can be tried in a machine, or at least an evaluation of the option; say in the PR what was only evaluated.
- [ ] **The audit:** the row in `nixos-module-audit.md`.
- [ ] Every Nix file stays under 300 lines.

## What the packages outside NixOS install and what they do not

Read 2026-12-18 from `packaging/Makefile`, the spec, `make-deb.sh` and the PKGBUILD (not built by whoever wrote this; see `nixos-module-audit.md` section 11 for what was and was not verified).

**Installed by `make install` (and so by the RPM, the deb and the Arch package):** `sysdeck`; the services `sysdeckd`, `signalsd`, `priorityd`, `powerd`, `fand`, `gpud`, `repod`, `groupd`, `ufwd` with `sysdeck-ufw-run`, `zfsd` with the six `sysdeck-zfs-run` classes, `sysctld`, `logindd`, `netd` and `selinuxd`, each with unit, bus policy, activation file and user; the udev rules and the five `*-permissions` scripts; the polkit actions and rules; the font. `install-window` adds `sysdeck-window` and the menu entries; `install-login` the login manager (`sysdeck-login`).

**Not installed by any of them yet** (NixOS has them through the module): the user services of the session and their bus files (`sysdeck-keyringd`, `sysdeck-clipboardd`, `sysdeck-sessiond`, `org.sysdeck.Keyring1`, `org.sysdeck.KeyringPrompt1`, in `packaging/user/`); the windows of the keyring (`sysdeck-keyring-prompt`, `sysdeck-keyring-search`, `sysdeck-clipboard-search`); `sysdeck-wm`, the bar, lock, notifyd, polkit window, shot, record and the portal (`xdg-desktop-portal-sysdeck` with `data/portal`). Until a package for them exists, the desktop is NixOS only, and the panels of the keyring and the clipboard in the TUI say that their service is missing on the other distributions. When they are added, `packaging/user/*.service.in` are the units to install under `%{_userunitdir}` (`/usr/lib/systemd/user`) with `@BINDIR@` filled in, and the bus files under `share/dbus-1/services`; they take no capability line, see `nixos-module-audit.md` section 11.

**Per package:**

- **RPM** (`packaging/rpm/sysdeck.spec`): builds every service of the Makefile and the login manager; it is the reference, the others follow it. Scriptlets start nothing (D-Bus does). Tried on AlmaLinux.
- **deb** (`packaging/deb/make-deb.sh`): the same build list as the RPM since 2026-12-18 (`sysdeck-zfsd` was missing and `make install` would have stopped). `Recommends` has `libpam-gnome-keyring` and `apparmor`. Not rebuilt after that change.
- **Arch** (`packaging/arch/PKGBUILD`): the same, services in `/usr/lib/sysdeck`. Not tried on Arch at all.

**The rule for a new unit, bus name or capability is the one above:** change the template in `packaging/` and every package follows; the NixOS module generates its units from the same templates.
