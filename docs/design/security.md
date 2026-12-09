# Security module

Decision record for the Security module (decided 2026-12-09, asked for by the user). Read this before changing the area; the rules in `AGENTS.md` still apply.

**One module, several tabs.** Security is a single entry of the module list with tabs inside, instead of one sidebar entry per topic: SELinux, AppArmor, audit logs and the security audit of services. The list is already long, the topics belong together, and a machine only has some of them (AlmaLinux has SELinux and `auditd`, Ubuntu has AppArmor, NixOS has neither by default), so a tab that does not apply to the machine is simply not shown.

**How it is built.**

- `sysdeck_panel::Tabbed` is the reusable piece: a `PanelView` that holds child panels and shows one at a time. `[` and `]` switch tab while the work area has the focus and the child is not taking typed text; every other key, the mouse, paste and drawing go to the child on show. The tab bar is drawn by `Tabbed` in the palette's colors; a child never draws it.
- A child is an ordinary panel (`PanelView`) with its own id, state, keys, jobs and catalog. Its jobs keep its own id, and the shell hands a message to the panel that `owns` that id (`PanelView::owns`, by default only its own id; `Tabbed` also owns its children's), which forwards it to the child (`PanelView::apply_to`). The shell needs no other change.
- `sysdeck-security` is the crate of the module: `pub fn panel()` builds the `Tabbed` with the tabs that apply. Each tab that has real logic is its own crate (`sysdeck-selinux`, `sysdeck-apparmor`, `sysdeck-auditlog`), each behind a feature of `sysdeck-security`, so an unwanted one can be left out of the build. Same size limit (300 lines per file) and same SRP as every panel.
- Everything is **read-only and unprivileged** in the first version. Changing the SELinux mode or loading an AppArmor profile would go through polkit and a service of its own, in the style of `sysdeck-ufwd`, with its own decision recorded here first.

**Order.**

1. `Tabbed`, `owns` and `apply_to` in `sysdeck-panel` and the shell (done, #238).
2. `sysdeck-security` with the security audit of services moved out of Services into `sysdeck-serviceaudit`, its first tab (done: read when the tab is first opened, `u` switches managers; see `services.md`).
3. Audit log (`sysdeck-auditlog`, done): the requests the privileged services of sysdeck write down (`sysdeck-audit`), read from the journal by `sdjournal`, the same documented exception as the Logs panel (read only, unprivileged, no process spawned). It keeps the newest 300 lines that look like a request (`uid N asked ...`) written by one of the eleven services that call `note_request`, chosen by the journal's own `_SYSTEMD_UNIT` field, which a program cannot set; one reading looks at 50,000 entries and 1.5 s at most; text is cleaned of control characters and cut at 300 characters; a refused request is marked. It is read when the tab is first opened and again with `r`. A user outside `systemd-journal`, `adm` and `wheel` is told they cannot read it. The `auditd` trail is not part of it yet: it needs its own decision, as `/var/log/audit` is root only.
4. (next) SELinux and AppArmor, read-only: mode, state and recent denials.
