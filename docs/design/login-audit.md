# Login audit

The evidence behind the decision to write our own login manager (`sysdeck-entryd`) and our own binding to PAM (`sysdeck-pam`). Read it before reopening that decision. The design that follows from it is in `docs/design/login.md`; the rules in `AGENTS.md` still apply.

Everything here was read in the source of the projects named, at the commits named, on 2026-12-09. Nothing was run. A claim is marked **[read]** when the code was read, and **[grep]** when it rests only on a search for an identifier: a missing identifier does not prove a missing protection (a systemd unit or a wrapper may add it), and each such case is listed in "Not verified".

## Scope and method

| Project | Version read | What it is |
| --- | --- | --- |
| greetd | `9cba565`, 2026-11-26 | Login daemon with its own PAM binding (~330 lines over `pam-sys`) and a separate worker |
| OpenSSH portable | `0b7ebf7`, 2026-12-06 | `auth-pam.c`: the reference for PAM inside privilege separation |
| Linux-PAM | `5179235`, 2026-12-08 | The library (limits, wiping, reference conversation) and the modules `pam_unix`, `pam_faillock`, `pam_selinux`, `pam_loginuid` |
| systemd | `72581e2`, 2026-12-08 | `src/login/pam_systemd.c`: what a session needs from PAM to exist in logind |
| pam_wrapper | `b44cd44`, 2025-06-11 | A way to test PAM applications against a private PAM stack |
| util-linux `login` | `4eceaac`, 2026-12-08 | The reference text login |
| GDM | `9825208`, 2026-11-23 | `daemon/gdm-session-worker.c` |
| SDDM | `d0937bc`, 2026-11-18 | `src/helper/backend/PamBackend.cpp`, `UserSession.cpp` |
| LightDM | `41aeddd`, 2026-11-23 | `src/session-child.c`, `greeter.c` |
| nonstick 0.1.2 | crates.io | Safe PAM bindings, MIT |
| pam-client2 0.5.6 | crates.io | Application wrapper, MPL-2.0 |
| pam 0.8.0 / pam-rs 0.9.5 | crates.io | The same code in two crates (same files, same line counts) |
| pam-sys 0.5.6, pam-sys2 1.0.2, libpam-sys 0.2.0 | crates.io | Raw FFI |

Counts of `unsafe` are of the word in `src/`: nonstick 103 (4 900 lines), greetd 38 (3 700), pam 33 (1 224), pam-rs 32 (1 386), pam-sys 21 (748), libpam-sys 10 (840), pam-client2 about 100 (of which about 20 are tests of its allocator). `cargo audit`, `cargo deny` and `cargo geiger` were not run on them.

## What Linux-PAM itself says

- **L-1 Limits [read].** `PAM_MAX_NUM_MSG` is 32, `PAM_MAX_MSG_SIZE` 512 and `PAM_MAX_RESP_SIZE` 512 (`libpam/include/security/_pam_types.h:246-248`). A conversation callback has a documented bound to check against; so has an answer.
- **L-2 The reference conversation validates its input [read].** `libpam_misc/misc_conv.c:286` rejects `num_msg <= 0` and null pointers.
- **L-3 Its own response wiping is not reliable, by its own words [read].** `_pam_drop_reply` overwrites each response and frees it, but with `_pam_overwrite`, and the header says above it: "Do NOT use these overwrite macros, as they do not reliable override the memory" (`_pam_macros.h:20-35`, `:55-66`). The reliable one is `pam_overwrite_n` (`explicit_bzero`, `memset_explicit` or a compiler barrier, `pam_inline.h`), which `pam_end` uses for the token, the old token, the user, the service, the host and the terminal (`pam_end.c:45-80`). **So once a password is handed to PAM, wiping it is PAM's job and is done unreliably in one path; every copy that stays on our side is ours to wipe.**

## Findings by project

### greetd (`9cba565`)

What it does well, and we copy:
- **G-1 [read]** The PAM work is in a **separate worker process** that talks to the daemon over a Unix datagram socket, with the messages in a fixed order (`InitiateLogin`, answers, `Args`, then `Start` or `Cancel`); anything else is an error (`session/worker.rs`).
- **G-2 [read]** `initgroups`, `setgid` and `setuid` happen in a **second `fork`**, so that `close_session` and `setcred(DELETE_CRED)` run afterwards as root in the parent; the comment says why (PAM treats an `exec` from the process that opened the session as a logout).
- **G-3 [read]** `PR_SET_DEATHSIG` on both children, and the socket's descriptor is `CLOEXEC` (`main.rs:26`; cleared on purpose for the worker at `session/interface.rs:104`).

What it lacks or gets wrong:
- **G-4 The greeter chooses what runs [read].** `Args { env, cmd }` comes from the greeter; `cmd` is joined with spaces into `sh -c "exec …"`, and the environment goes into PAM unfiltered before `open_session`, on purpose ("it allows them to affect PAM, more specifically `pam_systemd.so`").
- **G-5 No check of who connects [grep].** No `SO_PEERCRED` anywhere. The socket is `bind`-ed and `chown`-ed (`server.rs:186-188`) with a mode that comes from the `umask`; there is no `chmod`.
- **G-6 No protection of the memory [grep].** No `PR_SET_DUMPABLE`, `setrlimit` or `mlock` in the daemon or the worker: a core dump of the worker holds the password.
- **G-7 Wiping that may not happen, and an undefined behavior [read].** `Scrambler for String` writes zeros with plain stores and then drops the string, which the compiler may remove. `Scrambler for CString` writes through a pointer obtained from a shared reference (`as_ptr()` cast to mutable): undefined behavior.
- **G-8 A session can leak [read].** In `worker()`, between `open_session` and the `fork` there are several `?` (`getenvlist`, `CString::new`…). If one fails the function returns without `close_session`, `setcred(DELETE_CRED)` or `pam_end`; `PamSession` has no `Drop`.
- **G-9 Panics on outside data [read].** `get_user` does `to_str().unwrap()`, `set_item` does `CString::new(value).unwrap()`, `to_cstr` asserts the allocation.
- **G-10 The callback does not bound its input [read].** `calloc(num_msg as usize, …)` and `0..num_msg as isize` with no check; on error the responses are freed **without being wiped**.
- **G-11 Dependency [read].** It builds on `pam-sys` 0.5.6, the oldest of the raw crates, generated with `bindgen`.

### OpenSSH (`0b7ebf7`)

- **O-1 [read]** PAM runs apart from the rest: `auth-pam.c` forks (`:200`) and talks over a `socketpair` (`:833`), with explicit state for credentials and session (`sshpam_cred_established`, `sshpam_session_open`) and handling of a password that must change and of the maximum of tries.
- **O-2 [grep]** `platform_disable_tracing` (`PR_SET_DUMPABLE 0`, `platform-tracing.c:59-61`) is called from `ssh-agent.c` and `sftp-server.c`, and `ssh-agent.c:2695` sets `RLIMIT_CORE`. **It is not called from the PAM path.** The programs that hold secrets for long are protected; the one that handles the password in PAM was not found to be.

- **O-3 It wipes the password where it crosses [read].** After `mm_answer_authpassword` the privileged side calls `freezero(passwd, plen)` (`monitor.c:1096`), which clears before freeing. The only project here found doing it on the path of the password. OpenSSH is not a column of the matrix below (`auth-pam.c` was not read line by line); on the "wiped" row it would be a `✓`.
- **O-4 The privileged side enforces a state machine at run time [read].** `mon_dispatch_proto20` (`monitor.c:180`) lists every request the unprivileged side may make, with a flag for when it is allowed (`MON_ONCE`, `MON_AUTH`, `MON_ISAUTH`, `MON_AUTHDECIDE`, `MON_PERMIT`); `monitor_permit` switches entries on and off as the login advances, so a request out of turn is refused. It is the same idea as our requirement 1, enforced by a table instead of by types.

### util-linux `login` (`4eceaac`)

- **U-1 The sequence everyone converges on [read].** `setcred(ESTABLISH)`, `open_session`, `setcred(REINITIALIZE)`, undoing each step if the next fails (`login.c:1096-1109`); the comment says "follow openssh". `pam-client2` and `pam` do the same.
- **U-2 Fork before `setuid` [read].** "We must fork before setuid(), because we need to call pam_close_session() as root" (`:1155`). Same as greetd.
- **U-3 Cleanup on every failure [read].** `pam_close_session`, `setcred(DELETE_CRED)` and `pam_end` on the error path too (`:1222-1224`).
- **U-4 An allowlist for the environment [read].** The environment is destroyed unless asked to keep it, and only `LOGIN_ENV_SAFELIST` and a few variables survive (`:1272-1277`). The only project here that does it that way.
- **U-5 Delay and tries [read].** `FAIL_DELAY` sleep after a failure (`:235`) and 3 tries (`:93`, `LOGIN_RETRIES`).
- **U-6 [grep]** No `PR_SET_DUMPABLE`, `setrlimit` or `explicit_bzero` in `login.c`.

### GDM (`9825208`)

- **D-1 [read]** The worker is a D-Bus service of its own, with the greeter and the daemon as clients; connections carry a `GCredentials` (`gdm-session-worker.c:3156-3165`), so there is a notion of who the peer is. How it is enforced was not traced.
- **D-2 [read]** A comment records a PAM subtlety: "pam_setcred wants to be called as the authenticated user but pam_open_session needs to be called as super-user" (`:1599-1616`), and the setup does `setgid` then `initgroups` before it.
- **D-3 [read]** Cleanup in one place: `pam_close_session`, `pam_setcred(DELETE_CRED)`, `pam_end` (`:1206-1218`).
- **D-4 [grep]** No `PR_SET_DUMPABLE`, `setrlimit`, `explicit_bzero` or `memset_explicit` in the worker.

### SDDM (`d0937bc`)

- **S-1 Bounds on the callback [read].** `PamBackend.cpp:303`: `if (n <= 0 || n > PAM_MAX_NUM_MSG)` before `calloc` (`:338`). It follows L-1 and L-2, unlike greetd and the Rust crates.
- **S-2 Wiping that may not happen [read].** The answer is cleared with plain `memset` (`src/auth/AuthMessages.h:56`), which the compiler may remove.
- **S-3 [read]** `setgid` and `setuid` in `UserSession.cpp:287` and `:341`.
- **S-4 [grep]** No `PR_SET_DUMPABLE`, `setrlimit` or `explicit_bzero`.

### LightDM (`41aeddd`)

- **N-1 [read]** Order in `session-child.c`: `initgroups` (`:524`, "can be overridden in pam_setcred"), `setcred(ESTABLISH)` (`:532`), `open_session` (`:541`); no `REINITIALIZE` on that path. `pam_end` on each early failure and a closing sequence at `:835-840`.
- **N-2 No bound seen on the callback [read].** `calloc(msg_length, …)` in `session-child.c:151` and `greeter.c:413,696` with no comparison with 32 in what was read.
- **N-3 [grep]** No `PR_SET_DUMPABLE`, `setrlimit` or `explicit_bzero`.

### The PAM modules a login runs (Linux-PAM `5179235`, systemd `72581e2`; the parts named, read)

- **M-1 Existing and unknown users take the same time in `pam_unix` [read].** It runs the check twice, once for the real user and once for a made-up one, "so the runtimes are equal, making it more difficult to differentiate existing from non-existing users" (`modules/pam_unix/support.c:678-682`). Our manager must not add a difference of its own: same message, same path, same delay for an unknown user.
- **M-2 `pam_unix` cuts a long password without saying so [read].** When it hands the password to `unix_chkpwd` it does `if (len > PAM_MAX_RESP_SIZE) len = PAM_MAX_RESP_SIZE;` (`support.c:594`), so one over 512 bytes is checked as a different, shorter password. The helper runs with an empty environment and sanitized descriptors (`:545`). **An answer over the limit must be refused, not cut.**
- **M-3 `pam_faillock` has two costs [read].** For an unknown user it returns `PAM_IGNORE` and records nothing (`pam_faillock.c:162-172`), so being locked out tells that the user exists; and it lets anyone lock a real user out on purpose (defaults: 900 s window, 600 s lock, `:79-80`). Counting tries in the manager avoids neither the guessing nor the lock-out: **the policy (how many tries, which delay, a lock or not) is a decision with its trade-off written down**, not a default to inherit.
- **M-4 The delay after a failure is in `libpam` [read].** `pam_delay.c` applies it with a random variation of ±20% (`getrandom`), and an application can give its own delay function. Our fixed delay must keep a random part, or the time reveals a pattern.
- **M-5 `pam_selinux` fails closed and acts at `open_session` [read].** If it cannot set the context and SELinux enforces, it returns `PAM_SESSION_ERR` (`pam_selinux.c:582,592,604`); it sets the context for the next `exec` of the calling process (`set_exec_context`, `:450`). So the child that execs must be forked **after** `open_session` and has to inherit that context; to be tried on the virtual machine.
- **M-6 `pam_loginuid` writes `/proc/self/loginuid`** with `O_NOFOLLOW` (`pam_loginuid.c:71`). The kernel asks for a capability to do it (`CAP_AUDIT_CONTROL`; that comes from the kernel interface, not from this file): to confirm on the virtual machine when the unit's capabilities are set.
- **M-7 `pam_systemd` takes the properties of the session from the PAM environment first [read].** `XDG_SEAT`, `XDG_VTNR`, `XDG_SESSION_TYPE`, **`XDG_SESSION_CLASS`**, `XDG_SESSION_DESKTOP`, `XDG_AREA`, the inhibitors and **`XDG_SESSION_EXTRA_DEVICE_ACCESS`** (`pam_systemd.c:1865-1890`), and only then the process's own environment (`getenv_harder`, `:477`). Whatever enters the PAM environment before `open_session` therefore decides how logind sees the session. greetd puts the greeter's variables there on purpose (G-4). What logind does with each value was not examined.
- **M-8 The session belongs to the process that opens it [read].** `pam_systemd` asks logind to register `getpid()` as the session's leader (`pidfd_open(getpid_cached())` and `CreateSessionWithPIDFD`, `:868`); with a logind that answers with a FIFO it keeps that descriptor in the PAM data (`:1294`) so the session lasts as long as the process. **The worker that calls `open_session` must outlive the session**, as greetd and `login` already do (G-2, U-2). Whether that process leaves the cgroup of the service when logind adopts it, so that restarting the supervisor does not end the sessions, was not verified: it is a test on the virtual machine, and the RPM's `systemd_postun_with_restart` makes it matter.

### pam_wrapper (`b44cd44`, 2025-06-11), a way to test

- **T-1 [read]** A preloaded library: `LD_PRELOAD=libpam_wrapper.so PAM_WRAPPER=1 PAM_WRAPPER_SERVICE_DIR=<dir>` makes every PAM call read its service files from a directory of ours, with no root and without touching `/etc/pam.d` (`doc/pam_wrapper.1.txt`). It ships test modules: `pam_matrix` (users and passwords from a file), `pam_chatty` (produces info and error messages "to ensure that PAM clients react as expected"), `pam_get_items` and `pam_set_items`. GPL-3, which is compatible and does not matter for linking: it is a test tool and is not linked.
- **T-2** It fits the tests the audit asks for: the whole flow against `pam_matrix`, and the callback against `pam_chatty` (all four kinds of message, many lines). **It cannot exercise `pam_systemd` or `pam_selinux`**, which need logind and a policy: those stay for the virtual machine.
- **T-3 Not adopted, 2026-12-09 [read].** `pam_wrapper` is not in nixpkgs (`error: undefined variable 'pam_wrapper'` in devenv), and it is not needed: `pam_start_confdir` starts PAM with a folder of services of the test's own, and the other side is a small PAM module of ours compiled by the test. That is one dependency less and a module that does exactly what the tests need (a stock `pam_exec` with `expose_authtok` reads the password from the handle but does not ask for it). See `docs/design/pam-binding.md`, test 5.
- **Limits [read]:** a single commit was visible in the shallow clone and the last is from 2025-06; that it works with a Rust test binary that reaches `libpam` through our FFI was not tried.

### The systemd units they ship (read in full: `greetd.service`, `gdm/data/gdm.service.in`, `sddm/services/sddm.service.in`)

- **Y-1 No sandbox at all [read].** None of the three sets `LimitCORE`, `CapabilityBoundingSet`, `AmbientCapabilities`, `NoNewPrivileges`, `ProtectSystem`, `ProtectHome`, `PrivateTmp`, `PrivateDevices`, `ProtectProc`, `MemoryDenyWriteExecute`, `RestrictAddressFamilies`, `SystemCallFilter` or `UMask`. Each runs as full root with every capability. This settles, for the upstream units, the doubt that a unit might protect what the code does not (G-6, D-4, S-4). Distribution drop-ins and the unit of LightDM (it ships none in its repository; its packagers write it) were not read.
- **Y-2 The only hardened unit is not the login path [read].** GDM's `gnome-headless-session@.service.in` sets `NoNewPrivileges`, `CapabilityBoundingSet=` (empty), `SystemCallFilter=@system-service`, `MemoryDenyWriteExecute`, `RestrictAddressFamilies=AF_UNIX`, `ProtectProc=invisible` and more. It is the unit of the headless remote-desktop session, so the project knows how to write such a unit and did not apply it to the daemon that authenticates.
- **Y-3 None falls back to a console [read].** All three `Conflicts=` the `getty` of their virtual terminal, which is how they take its place, and restart on failure (`Restart=always`; greetd `StartLimitBurst=5` in 30 s, SDDM `StartLimitBurst=2` in 30 s). **None has an `OnFailure=` that brings the `getty` back.** When the start limit is reached the unit stays failed and that terminal is blank, with the `getty` it replaced stopped. GDM's only `OnFailure=` is `plymouth-quit.service`.

### The Rust crates

- **nonstick 0.1.2.**
  - **R-1 [read]** The only one that wipes correctly: `CHeapString::zero` uses `ptr::write_volatile` and runs on drop (`libpam/memory.rs:271-283`).
  - **R-2 [read]** **Its application API has no `open_session` and no `setcred`**: they exist only for modules (`module.rs`), and its README says they are "coming in a future release". Without them there is no logind session for a user.
  - **R-3 [read]** `pam_end` on drop (`libpam/handle.rs:155`). The conversation is a trait with four kinds of message. Largest surface (103 `unsafe`), a single maintainer, a repository of his own.
- **pam-client2 0.5.6.**
  - **R-4 [read]** Complete sequence in `Context::open_session` (`context.rs:346-375`, same as U-1) and a guard that closes the session on drop (`session.rs:184-198`). The callback validates its pointers and the number of messages (`ffi.rs:149-161`).
  - **R-5 [read]** **The password is not wiped**: the answer is a `CString` that is `strdup`-ed into C memory and then dropped untouched (`resp_buf.rs:93`).
  - **R-6 [read]** MPL-2.0; its README is still the original crate's and there is no changelog.
- **pam 0.8.0 and pam-rs 0.9.5.** Identical in the parts read.
  - **R-7 [read]** `PasswordConv` keeps the password in a `String` and builds a `CString::new(self.passwd.clone())` **on every prompt**, never wiped (`conv.rs:61-65`), then `strdup` (`:108`, `:115`).
  - **R-8 [read]** `calloc(num_msg as usize, …)` with no bound (`conv.rs:89`).
  - **R-9 [read]** `expect("Unix usernames should be valid UTF-8")` and `unwrap()` on `HOME`, `PWD`, `SHELL` (`client.rs:162-172`), and `expect` on the strings of `pam_strerror`, `pam_getenv` and `pam_get_user` (`functions.rs`): a panic from data PAM gives.
  - **R-10 [read]** They need `bindgen` and `libclang` to build (their vendored tree has `bindgen`, `clang-sys`, `regex`, `syn`).
- **libpam-sys 0.2.0 [read].** Declarations written by hand, MIT, `links = "pam"`, no logic. A sound base if we ever wanted to depend on the raw layer.

## What each one covers

`✓` seen in the code, `✗` absent or wrong in the code, `~` partial, `·` not reviewed. A `✗` from a search alone is marked in the findings above.

| | greetd | login | GDM | SDDM | LightDM | nonstick | pam-client2 | pam / pam-rs |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `setcred` and `open_session` in the right order | ~ | ✓ | ~ | · | ~ | ✗ | ✓ | ✓ |
| Callback bounded to PAM's own limits | ✗ | · | · | ✓ | ✗ | · | ✓ | ✗ |
| Secrets wiped in a way that cannot be optimized away | ✗ | ✗ | ✗ | ✗ | ✗ | ✓ | ✗ | ✗ |
| No panic from data PAM or the user gives | ✗ | n/a | n/a | n/a | n/a | · | · | ✗ |
| Session closed on every failure path | ✗ | ✓ | ✓ | · | ✓ | ✓ | ✓ | ✓ |
| Order of the steps enforced by the types | ✗ | ✗ | ✗ | ✗ | ✗ | ✗ | ✗ | ✗ |
| Peer of the greeter checked | ✗ | n/a | ~ | · | · | n/a | n/a | n/a |
| Environment from an allowlist | ✗ | ✓ | · | · | · | n/a | n/a | n/a |
| Worker not dumpable, no core dump | ✗ | ✗ | ✗ | ✗ | ✗ | n/a | n/a | n/a |

## Gaps nobody covers, and what we require

These are the rows with no `✓`, or one `✓` at most, and they are the requirements of `sysdeck-pam` and `sysdeck-entryd`:

1. **The order of the steps is a type, not a convention.** No project does it. A state (not authenticated, authenticated, account checked, session open) that offers only the next calls makes "open a session before checking the account" impossible to write.
2. **Every failure path closes what was opened.** One guard that holds the PAM handle, closes the session, deletes the credentials and calls `pam_end` on drop (G-8, U-3).
3. **A secret never exists as an ordinary string.** The answer is built directly in `calloc` memory and wiped with a volatile write, on every path including the error one; no `String`, no `CString`, no clone (G-7, R-5, R-7, S-2). Linux-PAM wipes what is handed over only unreliably (L-3); OpenSSH is the example of doing it right where the password crosses (O-3).
4. **The callback is bounded to what PAM says**: 1 to 32 messages, a message of at most 512 bytes and an answer of at most 512 (L-1, S-1). **This lowers our answer limit from 1024 characters to 512 bytes** (`MAX_ANSWER` in `sysdeck-greeter::login` counts characters; to be changed with the protocol), and **an answer over it is refused, not cut**: `pam_unix` cuts silently at 512 (M-2), so a longer one would be checked as a different password.
5. **No panic from outside data**: PAM's strings are bytes (not always UTF-8) and are converted lossily and cleaned; no `unwrap` on them; the callback catches any unwind, because a panic across `extern "C"` aborts the process (G-9, R-9).
6. **The worker cannot be read**: `PR_SET_DUMPABLE 0`, `RLIMIT_CORE 0` and its memory locked, set before the first password is read. Nobody was found to do it in the PAM path, and the upstream units add nothing either (G-6, O-2, U-6, D-4, S-4, N-3, Y-1). **What this protects against, exactly:** the process is root, so an attacker who can already read its memory has won anyway. The exposures are the ones that copy memory out of root's hands: a core dump written where more than root can read it, or **sent by a crash reporter** (ABRT, apport and the like ship dumps, memory included, to a server). That is the case worth closing, and it is cheap.
7. **The greeter does not choose what runs**: it sends a session id; the manager reads the command from folders that root owns (G-4).
8. **The environment is an allowlist**, as `login` does (U-4), and **nothing from the greeter reaches the PAM environment**: `pam_systemd` takes the class, seat, VT, type, desktop, inhibitors and extra device access of the session from there (M-7), so the manager sets them itself.
9. **The greeter is authenticated as a peer** with `SO_PEERCRED` on a 0600 socket with an explicit mode, not left to the `umask` (G-5).
10. **The unit is sandboxed, with each capability justified** (Y-1, Y-2): an empty bounding set but what the supervisor needs, `NoNewPrivileges` where the session start allows it, `LimitCORE=0`, `ProtectSystem`, `PrivateTmp`, `RestrictAddressFamilies=AF_UNIX`, a system-call filter. The exact list comes from testing on the virtual machine.
11. **A way back to a console when the login manager fails for good** (Y-3): `OnFailure=` bringing back the `getty` it replaced, tried by killing the greeter in a loop. None of the three units read does it.
12. **A policy against guessing chosen knowingly** (M-1, M-3, M-4): the same message, path and delay for an unknown user as for a known one, a random part in the delay, and a decision on locking (how many tries, for how long, and who may trigger it) with the cost of each option written next to it. The count of three tries per conversation does not stop guessing across conversations by itself.
13. **The steps that the projects agree on stay**: `setcred(ESTABLISH)`, `open_session`, `setcred(REINITIALIZE)` with rollback (U-1); the worker outlives the session and closes it as root (U-2); `initgroups`, `setgid`, `setuid` in the child that execs (G-2).

## The position, and its costs

**Why our own binding and not a crate.** No crate meets 1 to 6 together: `nonstick` has the wiping and no sessions (R-1, R-2), `pam-client2` has the sessions and no wiping (R-4, R-5), `pam` and `pam-rs` have neither and panic (R-7 to R-9). Patching one means carrying a fork of code we would then own and review anyway; `greetd` shows that a binding is about 330 lines, which is a size that can be reviewed whole.

**What it costs, said plainly.**
- It is `unsafe` code of ours, which `AGENTS.md` forbids today. The exception is to be recorded there, **limited to one crate**, with `forbid(unsafe_code)` everywhere else.
- A mistake here is a mistake in the code that handles passwords before anyone is logged in. The mitigations are in the design, not in our confidence: a file with all the `unsafe`, a `SAFETY` comment on each, layouts checked against the real `libpam`, fuzzing of the callback, Miri on what is plain Rust, mutation tests, a test PAM stack, and a review by someone other than the author before it is used on a real machine.
- It is Linux-PAM only. OpenPAM (BSD) is out of scope; the distributions we package for all use Linux-PAM.

**What we do not claim.** That greetd, GDM, SDDM or LightDM are insecure: they are used on millions of machines and several of the weaknesses above (wiping, core dumps) are hard to exploit. The claim is narrower: **none of them covers all of 1 to 13, and a manager that does is possible at a size that can be reviewed.**

## Not verified

- **Absence by search.** Every `[grep]` and every "no `PR_SET_DUMPABLE`" is a search for the identifier in the files named. The upstream units were read and add no protection (Y-1), but a distribution drop-in or a wrapper may; the unit of LightDM does not exist upstream and the packagers' ones were not read. `kernel.core_pattern` and what the machine does with a dump (`systemd-coredump`, a crash reporter) were not examined.
- **OpenSSH's PAM code** (`auth-pam.c`) was found by search and its structure read in outline (O-1); `monitor.c` was read only at its dispatch table and the password handler (O-3, O-4), not line by line.
- **The modules** were read only at the points named in M-1 to M-8. Not read: `pam_limits`, `pam_namespace`, `pam_keyinit`, `pam_env`, `pam_nologin`, `pam_lastlog`, and the inside of `unix_chkpwd`. **Not examined: what logind does with each value `pam_systemd` takes from the PAM environment (M-7)**, whether the process that opens a session leaves its service's cgroup (M-8), and whether `pam_selinux`'s exec context reaches the forked child (M-5). The last two are for the virtual machine.
- **GDM's** enforcement of `GCredentials` (D-1), and what **SDDM** and **LightDM** do about groups, were not traced.
- **`pam_wrapper`** was read from its documentation and the header of one module (T-1, T-2), not from its source, and was not tried with a Rust binary.
- **`cargo audit`, `cargo deny` and `cargo geiger`** were not run on the crates; `cargo audit` and `cargo deny` are installed in devenv now (`t-audit`, `t-deny`).
- **The 100 `unsafe` of `pam-client2` and the 103 of `nonstick`** were counted, and only the conversation, the response buffer and the session were read.

## Reproducing it

The sources were downloaded with `cargo vendor` (crates, nothing built) and shallow `git clone`s (projects), at the commits in the table above, into a scratch directory, and searched with `grep`. To check a finding, open the file and line named. The counts of `unsafe` are `grep -rn unsafe src | wc -l` in each crate.
