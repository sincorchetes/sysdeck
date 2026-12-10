# Trying the sysdeck login manager

**Experimental.** None of this has run as root on a real machine. Use a virtual machine with a
snapshot. The design and what is not verified are in `docs/design/login.md`.

## Before you start

- Keep a way in that does not depend on it: a snapshot, SSH, or a console on Ctrl+Alt+F3. Log in
  on that console once to see it works.
- Review `crates/sysdeck-pam` first (`docs/design/pam-binding.md` lists every `unsafe`).

Packages (a compositor for the screen, what the build needs, and software Vulkan for a virtual
machine with no GPU):

| System | Command |
| --- | --- |
| AlmaLinux 10 | `dnf install epel-release && dnf install cage git gcc pkgconf pam-devel mesa-vulkan-drivers libxkbcommon dejavu-sans-mono-fonts policycoreutils-python-utils` |
| Debian / Ubuntu | `apt install cage sway gcc pkg-config libpam0g-dev mesa-vulkan-drivers libxkbcommon0 apparmor-utils` |
| Arch | `pacman -S cage sway gcc pkgconf pam vulkan-swrast libxkbcommon` |

Rust comes from [rustup](https://rustup.rs). You also need a session to log into: any Wayland
session in `/usr/share/wayland-sessions`. `sway` above is only that. EPEL 10 has no `sway`, so
install AlmaLinux with a graphical environment and log into GNOME.

## Install

```sh
# As your user, from the top of the repository.
cargo build --release --locked -p sysdeck-entryd -p sysdeck-entry-worker \
    -p sysdeck-session-exec -p sysdeck-greeter -p sysdeck-window

sudo bash packaging/login/install.sh install   # changes nothing about how the machine logs in
sudo bash packaging/login/install.sh enable    # from the next boot
sudo reboot
```

On AlmaLinux and other SELinux systems the installer loads a policy module of its own, so
SELinux stays enforcing. It has not passed the whole list below yet: if something fails, set
`SELINUX=permissive` in `/etc/selinux/config`, reboot and send the logs.

## From the RPM

On AlmaLinux 10, instead of the steps above. If `install.sh` was used before, run
`sudo bash packaging/login/install.sh uninstall` first: its units would hide the package's.

```sh
sudo dnf install ./sysdeck-login-*.rpm          # changes nothing about how the machine logs in
sudo systemctl enable --force sysdeck-entryd    # from the next boot
sudo systemctl enable --force gdm               # to go back
journalctl -b -t sysdeck-entryd -t sysdeck-entry-worker -t greeter-compositor -t cage
```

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
- [ ] Killing `cage` four times within a minute ends at a text console on tty1.
- [ ] A locked account (`passwd -l`) and an expired one (`chage -E 0`) are refused with a reason.

## What is a draft

- **SELinux:** `sysdeck-entryd` is labelled `xdm_exec_t`, the domain the distribution already has
  for display managers. `selinux/sysdeck_login.cil` adds what that domain lacks: starting and
  stopping the unit of the login screen, which has a type of its own, and starting the console.
- **AppArmor:** the profile is in complain mode and blocks nothing.
