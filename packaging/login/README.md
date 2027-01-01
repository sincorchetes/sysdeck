# Trying the sysdeck login manager

**Experimental.** It has been tried only on virtual machines: AlmaLinux 10, Ubuntu 24.04,
Debian 13, Arch and NixOS (see "On NixOS" below). Use one with a snapshot. The design and what is not verified are in
`docs/design/login.md`.

## Before you start

- Keep a way in that does not depend on it: a snapshot, SSH, or a console on Ctrl+Alt+F3. Log in
  on that console once to see it works.
- Review `crates/sysdeck-pam` first (`docs/design/pam-binding.md` lists every `unsafe`).

Packages (what the build needs; the screen is shown by the kiosk of sysdeck, which draws with the
processor, so no compositor and no Vulkan are installed for it):

| System | Command |
| --- | --- |
| AlmaLinux 10 | `dnf install epel-release && dnf config-manager --set-enabled crb && dnf install git gcc pkgconf pam-devel libseat-devel libinput-devel libxkbcommon-devel dejavu-sans-mono-fonts policycoreutils selinux-policy-devel make` |
| Debian / Ubuntu | `apt install sway gcc pkg-config libpam0g-dev libseat-dev libinput-dev libxkbcommon-dev apparmor-utils` |
| Arch | `pacman -S sway gcc pkgconf pam seatd libinput libxkbcommon` |

Rust comes from [rustup](https://rustup.rs). You also need a session to log into: any Wayland
session in `/usr/share/wayland-sessions`. `sway` above is only that. EPEL 10 has no `sway`, so
install AlmaLinux with a graphical environment and log into GNOME.

## Install

```sh
# As your user, from the top of the repository. The kiosk, the compositor of the login screen
# (docs/design/kiosk.md), is a workspace of its own.
cargo build --release --locked --manifest-path crates/sysdeck-kiosk/Cargo.toml
cargo build --release --locked -p sysdeck-entryd -p sysdeck-entry-worker \
    -p sysdeck-session-exec -p sysdeck-greeter -p sysdeck-softwindow

sudo bash packaging/login/install.sh install   # changes nothing about how the machine logs in
sudo bash packaging/login/install.sh enable    # from the next boot
sudo reboot
```

The kiosk shows the window that draws with the processor, so the screen needs no GPU stack. On
AlmaLinux and other SELinux systems the installer loads two policy modules of its own: one for the
supervisor and the worker, and `sysdeck_kiosk`, with a domain for the kiosk and another for its window
(`docs/design/mac-policies.md`), so SELinux stays enforcing. If something fails there, set
`SELINUX=permissive` in `/etc/selinux/config`, reboot and send the logs. **The kiosk has been tried in
virtual machines only**; `tools/kiosk-try.sh` is the first try on a real one.

`cage` is not used any more (2026-12-31): an install of an earlier version is moved to the kiosk by
installing again, which also removes the file `/etc/sysdeck/greeter-compositor` that chose between them.

## On NixOS

With `nix/module.nix` already imported, add this to the machine. The login manager goes only in a
boot entry of its own, so the usual one stays exactly as it was:

```nix
{ lib, ... }:
{
  programs.sysdeck.wm.enable = true;  # the window manager, to run inside your session

  specialisation.sysdeck-login.configuration = {
    services.displayManager.gdm.enable = lib.mkForce false;
    # NixOS turns LightDM on by itself when no other is.
    services.xserver.displayManager.lightdm.enable = lib.mkForce false;
    programs.sysdeck.login.enable = true;
  };
}
```

`sudo nixos-rebuild boot`, reboot and pick the entry named `sysdeck-login` in the boot menu; to go
back, reboot into the usual one. **In that entry GNOME may not lock the screen** (it locks
through GDM): do not leave the machine unattended. Logs:
`journalctl -b -u sysdeck-entryd -u sysdeck-greeter`.

`sysdeck-wm` runs as a window from a terminal of your session (`sysdeck-wm foot`), or on the
bare screen from a text console. Add `programs.sysdeck.wm.session.enable = true;` to also choose
it in the login screen. There Super+Return opens a terminal, Super+Shift+X locks with
`sysdeck-lock` (`docs/design/lock.md`) and Super+Shift+E leaves; as a window, Alt takes the place
of Super.

A test in a virtual machine types a user and a password on the screen:
`nix build --impure --expr 'import ./nix/tests/login.nix { pkgs = import <nixpkgs> { }; }'`.

## From the RPM

On AlmaLinux 10, instead of the steps above. If `install.sh` was used before, run
`sudo bash packaging/login/install.sh uninstall` first: its units would hide the package's.

```sh
sudo dnf install ./sysdeck-login-*.rpm          # changes nothing about how the machine logs in
sudo systemctl enable --force sysdeck-entryd    # from the next boot
sudo systemctl enable --force gdm               # to go back
journalctl -b -t sysdeck-entryd -t sysdeck-entry-worker -t greeter-compositor
```

`packaging/rpm/docker-rpm.sh almalinux:10` (or `fedora:latest`) makes the RPMs with Docker.

## From the .deb or the Arch package

`packaging/deb/docker-deb.sh debian:trixie` (or `ubuntu:24.04`) and `packaging/arch/docker-arch.sh`
make them with Docker.

```sh
sudo apt install ./sysdeck-login_*.deb                 # Debian, Ubuntu
sudo pacman -U sysdeck-login-*.pkg.tar.zst             # Arch
sudo systemctl enable --force sysdeck-entryd           # from the next boot
```

To go back, name the unit the machine had. On Debian and Ubuntu it cannot be enabled, so the link
is made by hand:

```sh
sudo ln -sf /usr/lib/systemd/system/gdm3.service /etc/systemd/system/display-manager.service
sudo systemctl daemon-reload          # Arch: sudo systemctl enable --force gdm
```

## Getting out

- Ctrl+Alt+F3 (the compositor allows changing consoles).
- If the screen will not stay up, the supervisor gives `getty@tty1` back by itself.
- Boot loader: add `systemd.unit=multi-user.target` to the kernel line.
- `sudo bash packaging/login/install.sh disable` (or `uninstall`) and reboot.

## What to try

Tick each on each system; for anything that fails, send `sudo bash packaging/login/install.sh logs`.

- [ ] The screen appears after boot, with the sessions of the machine.
- [ ] A wrong password, three times: the same message each time, and it can be tried again.
- [ ] A user that does not exist gets the same message as a wrong password.
- [ ] `root` cannot log in.
- [ ] A right password starts the session, as your user (`id`), with `sudo` working.
- [ ] `loginctl show-session $XDG_SESSION_ID` says seat0, tty1, wayland, class user.
- [ ] `echo $XDG_RUNTIME_DIR` is set, and `ulimit -c` and `ulimit -l` are the usual ones.
- [ ] On SELinux, `id -Z` in the session is the user's context, not `xdm_t`.
- [ ] Logging out brings the screen back.
- [ ] `systemctl restart sysdeck-entryd` with a session open: the session stays and the screen
      does not take it over.
- [ ] Killing `sysdeck-kiosk` four times within a minute ends at a text console on tty1.
- [ ] A locked account (`passwd -l`) and an expired one (`chage -E 0`) are refused with a reason.

## What is a draft

- **SELinux:** the module `selinux/sysdeck_login.*` gives the supervisor and the worker a domain
  each, and `selinux/sysdeck_kiosk.*` the kiosk and its window (`docs/design/mac-policies.md`).
  The domain of the unit of the login screen has only what the script that starts the kiosk needs
  (narrowed 2026-12-31 by reading it; run from the RPMs on AlmaLinux 10 by `packaging/vmtest`,
  check `login`, with no denial). Only users of the `unconfined_u` kind were tried.
- **AppArmor:** the profile of `sysdeck-entryd` is in enforce (`docs/design/mac-policies.md`). The login screen itself (the kiosk) has none yet.
