# NixOS module for sysdeck

`package.nix` builds the programs from this repository: `sysdeck` (the terminal
dashboard), `sysdeckd`, `sysdeck-signalsd` and `sysdeck-priorityd` (the system
services). `module.nix` has four independent options:

- `services.sysdeckd.enable`: runs `sysdeckd` as a D-Bus-activated system service
  with least privilege.
- `services.sysdeckd.signals.enable`: runs `sysdeck-signalsd`, which sends signals to
  the processes of other users (see below). Off by default.
- `services.sysdeckd.priority.enable`: runs `sysdeck-priorityd`, which changes the
  niceness of the processes of other users, or lowers it (see below). Off by default.
- `services.sysdeckd.power.enable`: runs `sysdeck-powerd`, which applies a power profile to
  the CPU and the platform with **no capability** (see below). Off by default.
- `services.sysdeckd.fans.enable`: runs `sysdeck-fand`, which holds a fan at a speed, for a
  while at a time, with **no capability** (see below). Off by default.
- `services.sysdeckd.gpu.enable`: runs `sysdeck-gpud`, which limits the power a graphics card may
  draw, with **no capability** (see below). Off by default.
- `programs.sysdeck.enable`: installs the `sysdeck` command for every user.
- `programs.sysdeck.window.enable`: also installs `sysdeck-window` (`window.nix`) and the menu
  entries **sysdeck** and **sysdeck Terminal**. Off by default, so servers carry no graphics
  libraries.
- The desktop is `programs.sysdeck.wm.session.enable` (`wm-module.nix`): `sysdeck-wm`, our own
  window manager. The niri session that was here was removed on 2026-12-12.

They are separate on purpose: the dashboard works without the service (it only
cannot show the rules), and the service can run without the dashboard.

## Enable it

```nix
{
  imports = [ /path/to/sysdeck/nix/module.nix ];
  services.sysdeckd.enable = true;
  programs.sysdeck.enable = true;
}
```

Then `sudo nixos-rebuild test` (reverts on reboot) or `switch`.

If your configuration is a flake, a path inside an untracked directory is not
visible to it: reference the repository as a flake input or from a git-tracked
tree.

## What it installs

With `programs.sysdeck.enable`: the `sysdeck` command, in `/run/current-system/sw/bin`.

With `services.sysdeckd.enable`:

- The `sysdeckd` system user and group.
- The D-Bus policy (`share/dbus-1/system.d`) and activation file
  (`share/dbus-1/system-services`) for `org.sysdeck.Daemon1`, through
  `services.dbus.packages`.
- `sysdeckd.service` (`Type=dbus`, no `[Install]`): it starts on the first call
  to the bus name and runs as the `sysdeckd` user with only `CAP_NET_ADMIN`
  (needed to read nftables over netlink), `NoNewPrivileges` and a strict
  filesystem sandbox.

- The polkit actions (`share/polkit-1/actions/org.sysdeck.policy`) and
  `security.polkit.enable`. `sysdeckd` asks polkit before it answers, with the
  `org.sysdeck.*` actions: `org.sysdeck.firewall.read` for the rules.

With `services.sysdeckd.signals.enable`:

- The `sysdeck-signals` system user and group.
- The D-Bus policy and activation file for `org.sysdeck.Signals1`.
- `sysdeck-signalsd.service` (`Type=dbus`, no `[Install]`), run as `sysdeck-signals`
  with **only `CAP_KILL`** (it lets the service signal processes of other users; no
  other sysdeck service has it), no network and the same sandbox as `sysdeckd`.
- The polkit action `org.sysdeck.processes.signal`, `auth_admin` (the password is
  asked **every time**, never remembered). Every request, refused ones too, is written
  to the journal: `journalctl -u sysdeck-signalsd`.

With `services.sysdeckd.priority.enable`:

- The `sysdeck-priority` system user and group.
- The D-Bus policy and activation file for `org.sysdeck.Priority1`.
- `sysdeck-priorityd.service` (`Type=dbus`, no `[Install]`), run as `sysdeck-priority`
  with **only `CAP_SYS_NICE`** (it lets the service set the niceness of any process; no
  other sysdeck service has it), no network and the same sandbox as `sysdeckd`.
- The polkit action `org.sysdeck.processes.set-priority`, `auth_admin` (the password
  is asked **every time**). Every request, refused ones too, is written to the
  journal: `journalctl -u sysdeck-priorityd`.

With `services.sysdeckd.power.enable`:

- The `sysdeck-power` system user and group.
- **udev rules** (`SUBSYSTEM=="cpu"` and `"platform-profile"`, on `add` and `change`) that run
  a small script as root, as udev does for any rule: it gives the group `sysdeck-power`
  write access (`chgrp` and `chmod g+w`) to the files a profile sets and to nothing else:
  the governor and the energy preference of each processor, boost (`cpufreq/boost` or
  `intel_pstate/no_turbo`) and the platform profile. The list is the one of
  `sysdeck_core::power_profile::sysfs`, and the service writes exactly those.
- The same kind of rules for the **savings** (`SUBSYSTEM=="usb"` with `DEVTYPE=="usb_device"`,
  and `"scsi_host"`): the `power/control` of each USB device (not of its interfaces) and the
  `link_power_management_policy` of each SATA host. The list is
  `sysdeck_core::power_saving::files`; the service leaves keyboards and mice alone, so a
  device of the human interface class is never written even though the rule is as wide as
  the USB devices. `ReadWritePaths` gains `-/sys/devices` for them (the bus and class
  folders are links into it); only files the rule gave to the group can be written.
- The D-Bus policy and activation file for `org.sysdeck.Power1`.
- `sysdeck-powerd.service` (`Type=dbus`, no `[Install]`), run as `sysdeck-power` with
  **no capability at all** (`CapabilityBoundingSet=` empty), no network, and the same
  sandbox as the others except that `/sys` is opened for writing in the places of those
  files (`ProtectKernelTunables=false` and a short `ReadWritePaths`).
- The polkit action `org.sysdeck.power.apply`, `auth_admin_keep` (the authorization is kept
  for a few minutes; it can be undone by applying another profile). Every request,
  refused ones too, is written to the journal: `journalctl -u sysdeck-powerd`.
- A rule for **how the battery is charged** (`SUBSYSTEM=="power_supply"`): the
  `charge_control_end_threshold` and `charge_behaviour` of each supply of type `Battery`, and
  nothing else of it. Only some laptops have those files; a machine without them has nothing
  to give and the service refuses. The list is `sysdeck_core::battery_charge`, and
  `force-discharge` is never written.
- The polkit action `org.sysdeck.power.saving`, the same way, for the savings, and
  `org.sysdeck.power.charge` for the charge.

The service takes **no path and no value** from its caller, only the name of a profile
(`full-performance`, `performance`, `balanced`, `power-save`). What each one writes is
worked out from what the kernel offers on that machine, and a value the kernel does not
offer is never written. A laptop on its battery is refused `full-performance`, and gets no
boost from `performance`. If the udev rule did not run (the processors were set up before
the rule existed), `udevadm trigger --subsystem-match=cpu --action=add` runs it again; the
error the service gives says which files could not be written.

With `services.sysdeckd.fans.enable`:

- The `sysdeck-fan` system user and group.
- A **udev rule** (`SUBSYSTEM=="hwmon"`, on `add` and `change`) that runs a small script as root,
  as udev does for any rule: it gives the group `sysdeck-fan` write access to the `pwmN` and
  `pwmN_enable` files of the fans (N up to 16) and to nothing else of a chip.
- The D-Bus policy and activation file for `org.sysdeck.Fans1`.
- `sysdeck-fand.service` (`Type=dbus`, no `[Install]`), run as `sysdeck-fan` with **no
  capability at all**, no network, and `/sys` opened for writing only under `class/hwmon` and
  `devices`. `ExecStopPost` runs `sysdeck-fand --restore`, so however the service ends (stopped,
  crashed, killed) every fan it took goes back to what its chip was doing; what the chip did
  before is kept in `/run/sysdeck-fan`, which lasts as long as the machine is up.
- The polkit action `org.sysdeck.fans.control`, `auth_admin_keep`. Every request, refused ones
  too, is written to the journal: `journalctl -u sysdeck-fand`.

What the service allows is narrow on purpose. A speed is a whole percent from 25 to 100 (a fan
is never asked to stop). A hold is a **lease** of 90 seconds: it ends by itself unless it is
asked for again, so a panel that is closed or has crashed leaves the fans back under the chip's
control. Nothing is held when any sensor of the machine reads 85 degrees or more, and the fans
that were held are given back at once. Giving a fan back needs no password and always works. A
fan is named by its chip and place (`nct6775:nct6775.656:1`), never by a path.

With `services.sysdeckd.gpu.enable`:

- The `sysdeck-gpu` system user and group.
- A **udev rule** (`SUBSYSTEM=="hwmon"`, on `add` and `change`) that runs a small script as root:
  for each chip with a `power1_cap` whose device is a display controller (PCI class `0x03`) it
  gives the group `sysdeck-gpu` write access to that file and to nothing else.
- The D-Bus policy and activation file for `org.sysdeck.Gpu1`.
- `sysdeck-gpud.service` (`Type=dbus`, no `[Install]`), run as `sysdeck-gpu` with **no
  capability at all**, no network, and `/sys` opened for writing only under `class/hwmon` and
  `devices`.
- The polkit action `org.sysdeck.gpu.power-cap`, `auth_admin_keep`. Every request, refused ones
  too, is written to the journal: `journalctl -u sysdeck-gpud`.

A limit is a whole number of watts between the least and the most the chip itself says
(`power1_cap_min` and `power1_cap_max`, read each time), and a card is named by its PCI address
(`0000:03:00.0`), never by a path. The kernel forgets the limit at reboot, and giving the chip's
default back needs no password. Only drivers that offer `power1_cap` are covered (amdgpu);
NVIDIA's proprietary driver needs root to change its limit, and Intel gives no bounds, so neither
is touched.

**Who may do what is polkit's to decide.** The D-Bus policy lets every local user
reach the service, and each method asks polkit first. Reading the firewall rules needs
an administrator to authenticate (`auth_admin_keep`: the authorization is remembered
for a few minutes). In the dashboard, the Firewall panel says so and `a` asks for the
password; `sysdeck` registers its own polkit agent, so the prompt appears in the
terminal. If a desktop agent already serves the session, polkit uses it for requests
it has no terminal agent for.

## Check it

```sh
# Not running yet: D-Bus starts it on demand.
systemctl status sysdeckd

# Activates the service and asks for the active rules, one struct per rule.
# `b true` is `interactive`: polkit may ask for a password through the agent of
# your session. With `b false` it never does, and answers
# InteractiveAuthorizationRequired unless you authenticated a moment ago.
busctl --system call org.sysdeck.Daemon1 /org/sysdeck/Daemon1 \
  org.sysdeck.Firewall1 ListRules b true

systemctl status sysdeckd
journalctl -u sysdeckd -b
```

Expected: an array of rules (`chain`, interface, protocol, port, verdict,
counters) and the unit `active (running)` afterwards. Chains that `rustables`
cannot decode (for example `nixos-fw-log-refuse`, which uses `meta pkttype`) are
skipped and named in the journal as `sysdeckd: skipping chain ...`.

If something fails:
- `AccessDenied` from D-Bus: polkit refused the action, or the password prompt was
  cancelled.
- `InteractiveAuthorizationRequired`: polkit wants a password and the call was not
  interactive. Ask again with `b true`, or press `a` in the Firewall panel.
- `Failed` mentioning the authorization: polkit is not running.
- `ServiceUnknown`: the activation file or the unit name needs a fix.
- A failed unit or `Operation not permitted`: the sandbox or the capability.

In every case, share the `journalctl -u sysdeckd -b` output.

## Choose what is built

The package is built from the options that are on (`components.nix`): a service that is off is
not compiled, and the dashboard has one switch for each panel, in
`programs.sysdeck.modules.<panel>` (all on by default; the names are the cargo features of
`crates/sysdeck`, read from its `Cargo.toml`). For example, a dashboard with only the firewall and
the settings:

```nix
programs.sysdeck.modules = lib.genAttrs [ "bluetooth" "wifi" /* ...every other panel... */ ] (_: false);
```

A panel that is off is not compiled (`--no-default-features --features sysdeck/<panel>`). This is
not the `disabled` list of `config.toml`, which only hides a panel that is there.

`service-lib.nix` has the D-Bus files and the sandbox that every service shares, and
`hardware-module.nix` the three services that write `/sys` files through a udev rule.

## The configuration of sysdeck itself

`programs.sysdeck.settings` (`settings/`) renders `config.toml` from typed options, one for each
key of `sysdeck_core::config` with the bounds of the Rust code (a value out of them is an error when
the system is built, where the program would silently drop it), and the files of the window manager
(`settings.wm.*`: `wm.conf`, `wm-rules.conf` and the policy `wm-policy.conf`). When the window
manager is installed, those files are checked at build time with `sysdeck-wm --check`.

sysdeck reads only `~/.config/sysdeck/` and has no system-wide default, and the module does not
write into a home. So the files are **rendered to `/etc/sysdeck/`** and each user links or copies
them (`ln -s /etc/sysdeck/config.toml ~/.config/sysdeck/`; copy it if the Settings panel is to change
it). The policy is the exception: the window manager reads `/etc/sysdeck/wm-policy.conf` itself, and
the module installs it as a plain file of root (a copy, not a link, since a link would not count).
Test: `nix-build nix/tests/settings-eval.nix` (an evaluation, no virtual machine).

## The other options

- `programs.sysdeck.clipboard.enable` (default: with the session of `sysdeck-wm`): the clipboard
  history unit and `sysdeck-clipboard-search`.
- `programs.sysdeck.keyring.secretService.enable` (off) and `keyring.idleMinutes` (15).
- `services.sysdeckd.sysctl.enable` and `services.sysdeckd.logind.enable` (off): the two services
  that write one small file, from the units of `packaging/`.
- `programs.sysdeck.printing.enable` (off): `services.printing`, `cups-pk-helper`, and Avahi
  (`printing.discovery.enable`).
- `programs.sysdeck.machines.enable` (off, the panel is not built): libvirt, `libvirt-dbus` and
  `virt-viewer`; `machines.tpm.enable`, `machines.anyUserMayCall`.
- `programs.sysdeck.kiosk.enable` (off): `sysdeck-kiosk` and `sysdeck-kiosk-measure`
  (`kiosk-module.nix`). The kiosk is so far the prototype of the scanout of the compositor that is to
  replace `cage` on the login screen (`docs/design/kiosk.md`): it measures what a picture costs on a
  card, it shows no login screen and starts nothing. From a console (Ctrl+Alt+F3, no graphical
  session open) run `sysdeck-kiosk-measure [/dev/dri/cardN [seconds]]`: the three scenarios, each
  with and without `--keep-mapping`, saved in `kiosk-cardN.txt` in the folder where it is run.
  `nix-build nix/tests/kiosk-eval.nix` checks it. It also installs `sysdeck-kiosk-try`
  (`tools/kiosk-try.sh`): the first try of `sysdeck-kiosk --serve` on a machine, from a text console and as
  your user, which keeps what it says in one folder and one `.tar.gz` to send back (`docs/design/kiosk.md`,
  "Trying it on a machine"). `nix/tests/kiosk-try.nix` runs it in a virtual machine.
- `programs.sysdeck.login.compositor` (`cage`): the compositor of the greeter. `sysdeck-kiosk` shows what
  `sysdeck-softwindow` draws with the CPU, so it needs `window = "sysdeck-softwindow"` (an assertion says
  so). Its unit also has `LimitNOFILE=1024`, `MemoryMax=1G` and `TasksMax=64`
  (`docs/design/kiosk-audit.md`, F2 and F3). `nix/tests/login-kiosk.nix` runs the whole cycle of
  `nix/tests/login.nix` with it, in a virtual machine (it needs `/dev/kvm`), and checks the limits, what the
  window was and was not given, and a change of console and back. Not tried on a real machine.
- `programs.sysdeck.login.card` (`null`, which is `/dev/dri/card0`): the card that the kiosk shows the greeter
  on. **With two GPUs, say it**: the number of `cardN` is whichever the kernel found first (or the one that a
  virtual machine took), so use the path by PCI address, the same on every boot:
  `programs.sysdeck.login.card = "/dev/dri/by-path/pci-0000:73:00.0-card";` (`ls -l /dev/dri/by-path`).
  Only that card is used. Only for `compositor = "sysdeck-kiosk"` (an assertion says so); `kiosk-eval` checks
  that it reaches the script and that a value that is not a path of `/dev` is refused, and the virtual
  machine opens the kiosk through such a link.
- `programs.sysdeck.login.window` (`sysdeck-window`): the program that draws the greeter inside the
  compositor. `sysdeck-softwindow` draws with the CPU and `wl_shm`, with no GPU stack
  (`docs/design/kiosk.md`, "The greeter with no GPU"). `nix/tests/login-software.nix` runs the whole
  cycle of `nix/tests/login.nix` with it inside `cage` (a virtual machine, it needs `/dev/kvm`), and
  reads the text from the screen. `nix/tests/softwindow.nix` runs the tests of the CPU greeter in a
  build with a font given, so the tests that look at the ink of a letter do check it.

Tests that evaluate and build no program: `nix-build nix/tests/options-eval.nix` and
`nix-build nix/tests/settings-eval.nix`.

`nix-build nix/tests/printing-machines.nix` boots a virtual machine with printing, machines and the
settings on (about 20 seconds of machine; it needs `/dev/kvm`). It was run once, on 2026-12-18, and passes.
The other tests of `nix/tests/` need the programs of the workspace built and shared, and have not been run
by the one who wrote them down in `docs/design/nixos-module-audit.md`.
