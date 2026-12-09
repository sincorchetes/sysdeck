# Authorization

Decision records moved out of `AGENTS.md` unchanged (polkit, who may authorize, the TUI agent). Read this before changing the area; the rules in `AGENTS.md` still apply.

## Authorization

Decided 2026-11-30. Polkit is how privileged methods are authorized:

- sysdeck ships its **own polkit actions** (`org.sysdeck.*`), with `auth_admin_keep` as the default. None of them depends on `wheel` or `sudo`; who may authorize is whoever polkit lists as administrator on that system, and sysdeck defines no group of its own.
- `sysdeckd` checks every method with polkit (`CheckAuthorization`, the subject being the D-Bus caller), behind an `Authorizer` trait so tests use a fake service on a private bus. The D-Bus policy lets every local user reach the service; polkit decides, so there is no `wheel` policy.
- **A poll never prompts.** Methods take an `interactive` flag; only a deliberate user action (a key press) sets it. Periodic reads run without interaction and, when the authorization lapses, the panel falls back to what needs no privilege and says so.
- First actions: `org.sysdeck.firewall.read` and `org.sysdeck.processes.list-all`.
- **Process scope.** The TUI reads only the processes of its own uid from `/proc`, unprivileged. Every process of the machine comes from `sysdeckd` (`org.sysdeck.processes.list-all`), after authenticating. `/proc` is world-readable unless mounted with `hidepid`, so on a stock system this split limits what sysdeck offers rather than isolating anything; with `hidepid` (NixOS `security.hideProcessInformation`) it is a real boundary. `sysdeckd` does not get `CAP_SYS_PTRACE` for this: where `hidepid` is on, its unit joins the group that `hidepid` exempts.
- **Agent.** The TUI registers a text polkit agent so PAM asks for the password on the terminal. It registers for its own process (`unix-process`: pid and start time), so it does not depend on `XDG_SESSION_ID`. If the session already has an agent (a desktop one), registering fails with "already exists", the TUI does not register another and polkit uses that one. The agent lives in `sysdeck-auth` and has no screen: it sends what it needs to the shell over a channel.
