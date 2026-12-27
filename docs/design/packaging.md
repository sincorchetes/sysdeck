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

## User units set no capability bounding (decided 2026-12-18)

The units in `packaging/user/` (`sysdeck-keyringd`, `sysdeck-clipboardd`, `sysdeck-printingd`, `sysdeck-backup-watch`) do **not** set `CapabilityBoundingSet=` or `AmbientCapabilities=`. The user manager of systemd 262 is not root and has no `CAP_SETPCAP`, so it cannot apply either line, and the unit fails with `218/CAPABILITIES` (found by `nix/tests/session-units.nix`). They add nothing there: a process of an unprivileged user under `NoNewPrivileges=true` has no effective capability and cannot get one. Every other hardening key stays. The **system** units (`packaging/systemd/`), whose manager has the capability, keep their `CapabilityBoundingSet=` and `AmbientCapabilities=`.

**The policy of SELinux of the services** (2026-12-27) is a subpackage of the RPM, `sysdeck-selinux`, which `sysdeck` requires where `selinux-policy-targeted` is installed; its files are in `packaging/selinux/` and `mac-policies.md` says what it does and what was verified.

**The profiles of AppArmor of the services** (2026-12-27) are installed by the `.deb` (`make install-apparmor`, `packaging/apparmor/`) and loaded by its `postinst`; `mac-policies.md` says what they do and what was verified.
