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
