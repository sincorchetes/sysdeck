# NixOS module for sysdeck

`package.nix` builds both programs from this repository: `sysdeck` (the terminal
dashboard) and `sysdeckd` (the system service). `module.nix` has two independent
options:

- `services.sysdeckd.enable`: runs `sysdeckd` as a D-Bus-activated system service
  with least privilege.
- `programs.sysdeck.enable`: installs the `sysdeck` command for every user.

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

**Temporary rules until the terminal can ask for a password.** The D-Bus policy
still limits who can reach the service to root and the `wheel` group, and a polkit
rule lets `wheel` read the firewall rules without authenticating, so this behaves
as before. Both go away when the polkit agent of `sysdeck` lands; then polkit alone
decides and asks administrators for their password (`auth_admin_keep`).

## Check it

```sh
# Not running yet: D-Bus starts it on demand.
systemctl status sysdeckd

# Activates the service and returns the active rules, one struct per rule
# (run it as a member of `wheel`). The `b false` is `interactive`: the call does
# not open a password prompt.
busctl --system call org.sysdeck.Daemon1 /org/sysdeck/Daemon1 \
  org.sysdeck.Firewall1 ListRules b false

systemctl status sysdeckd
journalctl -u sysdeckd -b
```

Expected: an array of rules (`chain`, interface, protocol, port, verdict,
counters) and the unit `active (running)` afterwards. Chains that `rustables`
cannot decode (for example `nixos-fw-log-refuse`, which uses `meta pkttype`) are
skipped and named in the journal as `sysdeckd: skipping chain ...`.

If something fails:
- `AccessDenied` from D-Bus: you are not in `wheel`, or polkit refused the action.
- `InteractiveAuthorizationRequired`: polkit wants a password and the call was not
  interactive. Not expected for `wheel` while the temporary rule is in place.
- `Failed` mentioning the authorization: polkit is not running.
- `ServiceUnknown`: the activation file or the unit name needs a fix.
- A failed unit or `Operation not permitted`: the sandbox or the capability.

In every case, share the `journalctl -u sysdeckd -b` output.
