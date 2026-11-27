# NixOS module for sysdeckd

`module.nix` runs `sysdeckd` as a D-Bus-activated system service with least
privilege. `package.nix` builds it from this repository.

## Enable it

```nix
{
  imports = [ /path/to/sysdeck/nix/module.nix ];
  services.sysdeckd.enable = true;
}
```

Then `sudo nixos-rebuild test` (reverts on reboot) or `switch`.

If your configuration is a flake, a path inside an untracked directory is not
visible to it: reference the repository as a flake input or from a git-tracked
tree.

## What it installs

- The `sysdeckd` system user and group.
- The D-Bus policy (`share/dbus-1/system.d`) and activation file
  (`share/dbus-1/system-services`) for `org.sysdeck.Daemon1`, through
  `services.dbus.packages`.
- `sysdeckd.service` (`Type=dbus`, no `[Install]`): it starts on the first call
  to the bus name and runs with no capabilities, `NoNewPrivileges` and a strict
  filesystem sandbox. The nftables netlink reader will add `CAP_NET_ADMIN` and
  `AF_NETLINK`; polkit authorization comes after that.

## Check it

```sh
# Not running yet: D-Bus starts it on demand.
systemctl status sysdeckd

# Activates the service. Until the netlink reader lands it answers NotSupported.
busctl --system call org.sysdeck.Daemon1 /org/sysdeck/Daemon1 \
  org.sysdeck.Firewall1 ListRules

systemctl status sysdeckd
journalctl -u sysdeckd -b
```

Expected today: `ListRules` fails with `org.freedesktop.DBus.Error.NotSupported`
and the unit is `active (running)` afterwards. An `AccessDenied`/`ServiceUnknown`
error or a failed unit means the policy, the activation file or the sandbox needs
a fix: share the `journalctl` output.
