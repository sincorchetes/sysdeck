# Packaging

Decision records moved out of `AGENTS.md` unchanged (NixOS module and packaging/ (RPM, deb, Arch)). Read this before changing the area; the rules in `AGENTS.md` still apply.

## Packaging

Decided 2026-12-03. sysdeck is installed in two ways that must stay equal: on NixOS by `nix/module.nix`, and everywhere else by **`packaging/`**, whose `Makefile` installs the programs and what the services need (users in `sysusers.d`, D-Bus policy and activation files, systemd units with their sandbox and capabilities, udev rules and the scripts that give each service's group write access to the few `/sys` files it sets, and the polkit actions) and which the **RPM** (`packaging/rpm/sysdeck.spec`, tried on AlmaLinux), the **.deb** (`packaging/deb/make-deb.sh`, or `docker-deb.sh` to build it in a Debian or Ubuntu container) and the **Arch package** (`packaging/arch/PKGBUILD`, services in `/usr/lib/sysdeck`; not tried on Arch yet) also run. The services are installed **not enabled**: D-Bus starts each on its first call. The RPM builds **offline** from two tarballs made by `packaging/rpm/make-sources.sh` (`git archive` and `cargo vendor`; `vendor/` is `rustables`, patched by us, and is not part of the second). **A change to a unit, a capability, a udev rule or a bus name is made in both places.** A policy of SELinux for the services is not here yet: they run as `unconfined_service_t`.

**The icons are a font of our own** (decided 2026-12-12; see `icon-font.md`): `sysdeck-icons.ttf`, under the OFL, drawn by us at the Nerd Font code points. NixOS installs it by default (`programs.sysdeck.font`), and the RPM, deb and Arch packages put it in `/usr/share/fonts/sysdeck-icons/`.

**The font is an option** (decided 2026-12-12): `programs.sysdeck.font` is a list of packages and defaults to our own font; any Nerd Font can be put there, or `[ ]` for none. A Nerd Font brings the licenses of its icon sets (its patcher is MIT, its patched fonts OFL 1.1, and each icon set its own, itemized in its `license-audit.md`); ours brings none but the OFL.
