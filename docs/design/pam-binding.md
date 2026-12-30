# The binding to PAM (`sysdeck-pam`)

The design of the code that talks to Linux-PAM, written **before** the code so that each line of `unsafe` can be checked against the reason it is allowed. The requirements it answers are in `docs/design/login-audit.md` (R-numbers there are the findings, "requirement n" the list at its end); where it sits in the login manager is in `docs/design/login.md`. The rules of `AGENTS.md` still apply, and its one exception to "no `unsafe` of ours" is this crate.

Everything about Linux-PAM below was read in its headers and manual pages (`libpam/include/security/_pam_types.h`, `pam_appl.h`, `pam_start.c`, `pam_end.c`, `pam_item.c`, `doc/man`) at commit `5179235`, and is marked when it is not.

## What it is and is not

- **Is:** the application side of PAM for one login: start a transaction, answer what PAM asks, authenticate, check the account, open a session, read the environment PAM built, close it. Linux-PAM only; `compile_error!` on any other system. 64-bit only (the layouts below are checked for it).
- **Is not:** a conversation with a screen (the manager supplies one through a trait), a way to start the session as the user (a separate helper program does that, see "Decisions"), or a PAM module. No `pam_chauthtok`: an expired password is refused with a message (not in the first version). No `libpam_misc`: nothing in it is needed and one library less is linked. No `bindgen` and no `build.rs`: the few declarations are written by hand and checked by tests.

## The public API

A login is a value whose type says how far it has got, so a call out of order does not compile (requirement 1). Every step takes the login **by value** and gives back the next, or an error that has already ended it.

```text
start(service, user, conversation) ─▶ Login<Fresh>
Login<Fresh>       ─ authenticate()   ─▶ Login<Authenticated>   or Failure
Login<Authenticated> ─ check_account() ─▶ Login<Authorized>      or AccountFailure
Login<Authorized>  ─ open_session()   ─▶ OpenSession             or Failure
OpenSession        ─ close()          ─▶ ()                      (also on drop)
```

- `Service` and `UserName` are checked values (no NUL, not empty, no control character, at most 256 bytes), never bare strings: a NUL would cut the name PAM sees. A `UserName` also has no `/` or `:` and is neither `.` nor `..`, because modules build paths with it and `:` separates the fields of `passwd` (found in review, 2026-12-10); anything else stays, for `ana@example.org` and `DOMAIN\ana`. The manager answers such a name as a wrong password. A `TtyName` has no `..`.
- **One transaction per attempt.** A wrong answer ends it; the manager starts a new one for the next try, with the user it already has. PAM allows calling `pam_authenticate` again on the same handle, but then what a module remembered (tries, the token) lives on between attempts, and a clean handle is easier to reason about.
- **After `authenticate` the user is read back** with `user()` (`pam_get_item(PAM_USER)`): a module may have changed it, and what must be logged in is what PAM says, not what was typed. The pointer PAM returns is inside the handle and valid until the next PAM call, so it is copied at once.
- `Login<Authorized>` can set what the manager decides before the session opens: `set_tty` (`PAM_TTY`) and `set_env(name, value)` (`pam_putenv`). Nothing from the greeter goes through here (audit M-7); the manager chooses the names, and the binding only checks that they are well formed.
- `OpenSession::env()` gives the environment PAM built (`pam_getenvlist`), copied into owned values; the memory PAM hands over is freed at once (`pam_getenvlist` says it "will never be free()'d by libpam").
- **Not `Send` and not `Sync`**, by having a raw pointer: one login, one thread. Whether a PAM handle may be moved between threads was not looked into, and nothing needs it.

### The conversation

```rust
pub trait Conversation {
    fn ask(&mut self, style: Style, text: &[u8]) -> Reply;
}
pub enum Style { Visible, Hidden, Info, Error }
pub enum Reply { Nothing, Answer(Secret), Cancel }
```

- `text` is bytes, not `str`: PAM's messages are not always UTF-8 (audit R-9). The manager cleans them (lossily, no control characters) before showing them.
- An `Answer` is a [`Secret`](../../crates/sysdeck-pam/src/secret.rs): it is copied into the buffer PAM will own and **dropped, so wiped, right after**. For `Info` and `Error` the reply is `Nothing`; anything else is an error of the conversation.
- `Cancel` makes the callback return `PAM_CONV_ERR`, which ends the step with a failure.

### Errors

A failure carries a **kind**, which the manager may show, and the **raw code**, which only goes to the journal (requirement 12: the user must not learn more than "rejected").

| Step | Kind | PAM codes |
| --- | --- | --- |
| `authenticate` | `Rejected` | `AUTH_ERR`, `USER_UNKNOWN`, `MAXTRIES`, `PERM_DENIED` |
| any | `Aborted` (end the login now) | `ABORT` |
| any | `Unavailable` | every other code: `SERVICE_ERR`, `SYSTEM_ERR`, `BUF_ERR`, `AUTHINFO_UNAVAIL`, `CRED_INSUFFICIENT`, `CONV_ERR`, `OPEN_ERR`, `SYMBOL_ERR`, `SESSION_ERR`, `CRED_ERR`... |
| `check_account` | `AccountFailure::MustChangePassword` | `NEW_AUTHTOK_REQD` |
| `check_account` | `AccountFailure::Expired` | `ACCT_EXPIRED` |
| `check_account` | `AccountFailure::Denied` | `AUTH_ERR`, `PERM_DENIED`, `USER_UNKNOWN` |

`authenticate` also passes `PAM_DISALLOW_NULL_AUTHTOK`: an empty password is not a password. `PERM_DENIED` is also what `libpam` itself returns when a stack has **no modules at all** (`PAM_MUST_FAIL_CODE`, `pam_dispatch.c`), so a service that is not configured looks to the user like a rejection: it fails closed, and the code in the journal is what tells an administrator which it was. An unknown user and a wrong password are the same kind, `Rejected`, from the same step: the binding cannot add a difference (audit M-1). Only after authentication can the account be told apart, which is the user's own information.

## The calls, and the bytes

The declarations written by hand, with the values read in the headers:

| Declaration | Value or signature (checked in the header) |
| --- | --- |
| `struct pam_message` | `{ int msg_style; const char *msg; }` |
| `struct pam_response` | `{ char *resp; int resp_retcode; }`, `resp_retcode` "currently un-used, zero expected" |
| `struct pam_conv` | `{ int (*conv)(int, const struct pam_message **, struct pam_response **, void *); void *appdata_ptr; }`; **`msg` is an array of pointers**, not a pointer to an array |
| styles | `PAM_PROMPT_ECHO_OFF` 1, `PAM_PROMPT_ECHO_ON` 2, `PAM_ERROR_MSG` 3, `PAM_TEXT_INFO` 4; `PAM_RADIO_TYPE` 5 and `PAM_BINARY_PROMPT` 7 are Linux extensions and are **refused** (`PAM_CONV_ERR`) |
| limits | `PAM_MAX_NUM_MSG` 32, `PAM_MAX_MSG_SIZE` 512, `PAM_MAX_RESP_SIZE` 512 |
| flags | `PAM_SILENT` 0x8000, `PAM_ESTABLISH_CRED` 0x2, `PAM_DELETE_CRED` 0x4, `PAM_REINITIALIZE_CRED` 0x8 |
| items | `PAM_USER` 2, `PAM_TTY` 3 |
| return codes | the ones in the table above, by their values in `_pam_types.h` (`PAM_SUCCESS` 0 … `PAM_ABORT` 26, `PAM_CONV_ERR` 19, `PAM_BUF_ERR` 5) |
| functions | `pam_start`, `pam_end`, `pam_authenticate`, `pam_acct_mgmt`, `pam_setcred`, `pam_open_session`, `pam_close_session`, `pam_get_item`, `pam_set_item`, `pam_putenv`, `pam_getenvlist`; plus `calloc` and `free` of libc |

**Layouts.** Written `#[repr(C)]` with exactly those fields, so the C ABI gives the same layout. A test asserts, for the 64-bit targets, `size_of` and `offset_of` of each (`pam_message` 16 bytes, `msg` at 8; `pam_response` 16 bytes, `resp_retcode` at 8; `pam_conv` 16 bytes, `appdata_ptr` at 8). A wrong declaration is the one mistake no compiler sees, so a second check runs against a real `libpam` (see "Tests").

**The lifetime of what is passed.**
- `pam_start` **copies** the `pam_conv` struct (`memcpy` in `pam_start.c`), so the struct can be a local; what `appdata_ptr` points to must live until `pam_end`. It is a `Box<Box<dyn Conversation>>` owned by the login and freed after `pam_end`.
- After `pam_end` the handle and everything PAM gave out is invalid (manual of `pam_end`). Type states make using a handle after that impossible: the only way to end is to consume the value.
- `pam_end(handle, status)` takes a status that the modules' cleanup functions read. The manual says it is the last one PAM returned; here it is **the first failure, or 0**: after a failing step the calls that undo what was done succeed, and the modules would clean up as for a login that went well. The login keeps it and the guard passes it.

## The `unsafe`, one by one

Every use is in `ffi.rs`, `converse.rs`, `raw.rs`, `envlist.rs` or `wipe.rs`, `#[allow(unsafe_code)]` on the smallest item that needs it, with a `SAFETY` comment that is the row of this table. A reviewer's job is to check each row against the code.

| # | Where | What | Why it holds |
| --- | --- | --- | --- |
| U1 | `extern "C"` block | Declares the PAM functions | The signatures are those of `pam_appl.h`; types are `c_int`, `c_char`, `c_uint` of `std::ffi`. Checked at link time by name only: see "Tests" for the rest |
| U2 | each call of a PAM function | Passes the handle and strings | The handle came from a successful `pam_start`, is non-null and has not been ended: the states and the `Drop` guard are the only way to hold it. Strings are `CString`s that outlive the call |
| U3 | `converse` | Reads `msg[i]` and `msg_style` | The output pointer is checked and set to null first, so no failure leaves PAM a pointer; `num_msg` is checked to be 1 to 32 and the array to be non-null before anything is read; each `msg[i]` is checked non-null. `msg` is an array of pointers, as Linux-PAM passes it |
| U4 | `bounded_text` | Reads the text up to its NUL | PAM guarantees a NUL-terminated string; at most 513 bytes are read anyway, so a module that forgot the NUL gets the conversation error and not a process that reads on until it dies (review, 2026-12-10) |
| U5 | `converse` | Turns `appdata_ptr` into `&mut Box<dyn Conversation>` | The pointer is the one `start` made from a box the login owns; only this callback uses it, and only during a PAM call made through `&mut self` of the login, in one thread, so there is no other reference. **Assumption:** no module calls the conversation from two threads at once, which Linux-PAM does not allow of a handle |
| U6 | `converse` | `calloc` the responses and each answer, `free` them | Sizes are checked (32 × 16 bytes; at most 513 bytes an answer). On success PAM owns them and frees them (`_pam_drop_reply`). On any error everything allocated is **wiped and freed** here, and `*resp` is left null |
| U7 | `converse` | `catch_unwind` around the call into the manager | A panic must not cross `extern "C"`. It becomes `PAM_CONV_ERR`, with U6's cleanup. The crate does not build with `panic = "abort"`, which would skip both |
| U8 | `user()` | `pam_get_item(PAM_USER)` result to `CStr` | The pointer is inside the handle and valid until the next PAM call; it is copied before any |
| U9 | `envlist.rs`: `take` | Walks and frees the `pam_getenvlist` array | A NULL-terminated array of `malloc`'d strings, which the caller frees. The walk stops at the NULL; the entries are copied (at most 256 of at most 4096 bytes: more is a failure, not a cut; an entry that is not `NAME=value` with a plain name is left out), and then **every string and the array are wiped and freed once**, whatever was found. The free is a parameter, so the tests check the wipe at each release. The length is not bounded while reading, unlike U4: `libpam` makes these strings itself, and each must be wiped whole |
| U10 | `Drop` of the guard | `pam_close_session`, `pam_setcred(DELETE_CRED)`, `pam_end(status)` | Runs once (a flag), in this order, only for what was opened; errors are ignored there because there is nobody to tell, and the guard of a login that never opened a session only calls `pam_end` |
| U11 | `wipe.rs` | `write_volatile` of zero to each byte | The byte comes from a `&mut [u8]`, so it is valid and exclusive. Volatile, with a compiler fence, so the write is not removed as dead before the free |
| U12 | `raw.rs`: `start_with` | `Box::from_raw` of the conversation when `pam_start` fails | The box was made just above. `pam_start` copies the `pam_conv` struct into the handle, which it frees on every failure, and does not call the conversation, so nothing keeps the pointer (`pam_start.c`) |

**Review (2026-12-10), rows U1 to U12.** Done by the maintainer in four blocks with the code in front, with the answers of a second assistant; the author of the code set the questions, so it is not an audit by an independent expert. U1 was checked against the headers of AlmaLinux 10 and the test of the layouts run there. What it changed: user and terminal names that could reach another path are refused (#289); a message is read with a bound, `*resp` is nulled first and the crate does not build with `panic = "abort"` (#290); rows U11 and U12, which were missing; why U9 reads to the NUL (#291). Left as an assumption: no module calls the conversation from two threads (U5). Outside this crate, closed the same day: the greeter types into a `Secret`, which is moved to the socket and never copied. It still passes through the window and the pseudo-terminal before the greeter reads it, and with greetd as the backend it is copied into JSON.

There is no `unsafe impl` (no `Send`, no `Sync`), no `transmute`, no pointer arithmetic outside U3 and U9, and no `unsafe` in the public API.

## The session sequence

`open_session` does what `login`, OpenSSH and `pam-client2` do (audit U-1), undoing each step if the next fails: `pam_setcred(ESTABLISH_CRED)`, `pam_open_session`, `pam_setcred(REINITIALIZE_CRED)`. The returned `OpenSession` holds the login: while it lives the PAM session is open, and the process that holds it is the one `pam_systemd` registered as leader (audit M-8). It must outlive the session; dropping it closes it.

## Tests

1. **Safe parts, unit:** the checked names, the error table (every code of the table, and the ones not in it), the refusal of styles 5 and 7.
2. **The callback, called by hand.** `converse` is an ordinary `extern "C"` function that does not need `libpam`, so the tests build `pam_message` arrays and call it: 0, 1, 32 and 33 messages; a negative count; null pointers; a text of 512 and of 513 bytes; each style; a handler that panics, that cancels and that answers 512 and 513 bytes; what is allocated is freed on every error path and **wiped**. The cleanup is a function that takes the function that frees as a parameter, so a test passes one that checks the bytes are zero before releasing them: a buffer cannot be read after it is freed.
3. **Miri** (built, `t-miri`) runs every test that calls neither `libpam` nor `cc` (the callback, the environment list, `Secret`, the wipe, the names and failures); it handles `calloc` and `free`. It needs nightly, taken from `fenix` as a toolchain that only `t-miri` and `t-fuzz` put on their `PATH`. There is no CI yet, so both are run by hand: after any change to an `unsafe`.
4. **Layouts against the real header** (`layout_tests.rs`, built). A test compiles, with `cc`, a few lines of C made from one table, which print `sizeof` and `offsetof` of the three structs and the value of every constant used (all of them live in `ffi.rs`, and the codes the tests of the failures name are included), and compares them with ours; adding a constant to one side and not to the other fails. A wrong declaration fails there, not in a login.
5. **The whole flow against the real `libpam`, with no root and no wrapper.** `pam_start_confdir` (in Linux-PAM since the release whose NEWS announce it, present at the commit read) starts PAM with a folder of services that the test makes, so nothing of `/etc/pam.d` is touched. The stock modules cannot be the other side: `pam_exec` with `expose_authtok` reads the password from the handle but **does not ask for it** (`pam_exec.c` calls `pam_get_item`), and `pam_unix` needs the shadow file. So the test compiles, with `cc`, **a PAM module of our own** (about 40 lines of C, in the tests of the crate) that: asks for a password (`pam_get_authtok`) and compares it with one given as an argument; sends a number of info and error messages (`pam_info`, `pam_error`); asks a visible question (`pam_prompt`); and writes a line to a file for `pam_setcred`, `pam_open_session`, `pam_close_session` and for the cleanup of the handle, so a test can check that `pam_end` and the close of the session ran. With it: a right and a wrong password; an unknown user; many messages; a conversation that cancels; a failure in each step; a drop at each state. `pam_wrapper` was the first idea and is not used: it is not in nixpkgs, and this needs one dependency less (audit T-3).
6. **Fuzzing of the callback** (built, `t-fuzz`, `crates/sysdeck-pam/fuzz`) with arbitrary arrays of messages and replies, with AddressSanitizer. The harness is inside the crate (`converse/fuzzing.rs`, only under `cfg(fuzzing)` or tests), so the `unsafe` it needs stays here; it checks that every block is wiped before it is freed, that a failure hands nothing over and that a success hands over what was answered. A panicking conversation is left to the unit tests, because libFuzzer aborts on any panic. `libfuzzer-sys` ((MIT or Apache-2.0) and NCSA, all GPL-3 compatible) is only in that package, which is its own workspace and is not shipped. First run, 2026-12-10: 8 million inputs in 5 minutes, no failure.
7. **Mutation tests** on the safe parts and the callback. A mutant that removes a wipe or a bound must be caught by 2.
8. **The virtual machine**, for what `pam_wrapper` cannot do: `pam_systemd` (the session in logind, its scope and the cgroup of the process that opened it), `pam_selinux`, `pam_loginuid`, `pam_faillock`.

## Decisions, taken for security first

What the binding does not do, and the rule for each: the least `unsafe` and the least privilege that can work, even where it costs a little more. Each was decided on 2026-12-09 after reading the code named.

### D1 Starting the session as the user: a helper program, and no `fork` of ours

The session has to be started by a process that drops from root to the user (groups, group, user) and runs the command. In Rust that is `fork`, which is `unsafe` (greetd does it that way). It is done here without it:

- **The worker runs a small helper**, `sysdeck-session-exec`, with `std::process::Command::spawn` (safe), as root. It stays as the parent: it waits for it and then closes the PAM session as root, which cannot be done after dropping privileges (audit U-2). **A worker that is told to end (`SIGTERM`, `SIGHUP`) still closes it** (security audit M15, `sysdeck-entry-worker/src/ending.rs`): left to the signal it died where it stood, with `pam_close_session` and `pam_end` not called, and it is told to end whenever the unit of the login manager is stopped. Nothing is closed from the signal: the worker is made to reach its usual end, by hanging up on the greeter while it talks and by telling the session to end while one runs. The signals are heard with `signal-hook` (already in the build, MIT or Apache-2.0; decided 2026-12-29), a handler and not a blocked mask, because what a module of PAM starts from the worker inherits a mask and would stop answering `SIGTERM`.
- **The helper** (`forbid(unsafe_code)`, no `fork`) does, in this order and all with the safe functions of `nix` (built, as `sysdeck-session-exec`; `nix` and not `rustix` because its `setresuid` and `setresgid` are those of glibc, which act on the whole process, where the system calls of `rustix` act on one thread): is root and refuses uid 0 (D4); refuses to run if a descriptor other than 0, 1 and 2 was inherited (a leak into a session stops the login instead of going unseen), and looks again, after the lookups of the user and the groups through NSS and before the stream of the journal is opened, for a descriptor above 2 that is **not** closed on `exec` (read from `/proc/self/fdinfo`): a module of NSS that left one open, as root, would give it to the session (audit of 2026-12-30, S-14; one that is closed on `exec`, as sssd and nscd keep, does not reach it and is let be); `setgroups(list)`, `setresgid`, `setresuid` (groups first, user last, all three ids); then `set_pdeathsig(SIGTERM)` **after** the drop, because changing the ids clears it, and looks again that the worker is still its parent; `setsid`; **checks** that it cannot get root back (every way back to root must fail, and the real, effective and saved ids and the groups it reads back must be exactly the user's), as `sudo` and OpenSSH do; `chdir` to the home; opens, **as the user**, a stream of the journal of its own (`/run/systemd/journal/stdout`, with the file name of the program as the identifier) and gives it to the session as both outputs, so that what a session prints is the user's in the journal and never a line of `sysdeck-entryd.service`, where the logins are audited (a session with no such stream is not started; security audit M14); clears the environment and sets the one it was given; and ends with `Command::exec`, which replaces it and is safe. A failure at any step is the exit of the helper with an error: nothing is run as root by mistake.
- **How it is tested** (2026-12-30). The order and the checks, with a fake system (`run/fake.rs`). The real calls of `os.rs`, as a user (`os/tests.rs`): what it reads back is what `/proc/self/status` says, taking the ids or the groups of root is refused and said so, and the new session, the folder and the signal at the death of the parent are tried in a copy of the test program. Dropping for real, in `nix/tests/login.nix`: the process of the session has the user's real, effective, saved and file ids, exactly her groups (one besides her own is there), no capability permitted, effective or ambient, and no descriptor but 0, 1 and 2. One capability is left inheritable: `CAP_WAKE_ALARM`, which `pam_systemd` gives a session of a user since systemd 254 and is set before the drop. With nothing permitted it gives nothing, and the ambient one that `pam_systemd` meant is lost with the change of uid (under GDM the session keeps it). The only mutants not caught are those of the probe that root cannot be taken back, which only a drop that went wrong could tell apart (`.cargo/mutants.toml`).
- **The list of groups** comes from `getgrouplist` (D2), not from `/etc/group`: it must follow NSS.
- **The command and the environment** are given by the worker from the catalog and from what PAM built, never from the greeter.
- **Costs.** One more `exec`, a few milliseconds. The SELinux context that `pam_selinux` sets at `open_session` applies to the *next* `exec` of the worker, which is the helper's, not the final command's (audit M-5): to be verified on the virtual machine; if the session ends in the wrong domain the fix is a transition in the policy, not code. Wayland sessions only: no controlling terminal is set up, which would need `ioctl` on a VT (`unsafe`); text-mode sessions are out, as already decided.

**Rejected, with why:**
- *Delegating to systemd* (a transient unit with `User=` and `PAMName=`): it would remove the most code, but `src/core/exec-invoke.c` shows what it does: `pam_start`, `pam_acct_mgmt`, `pam_setcred(ESTABLISH)` (whose failure it logs and **ignores**) and `pam_open_session`, on **a new handle that never authenticated**. The only way to give a module the password is a credential, `pam.authtok.<service>`, which puts it in the hands of PID 1. Modules that need the handle that did authenticate (unlocking a keyring, `systemd-homed`) would not get it, or the password would travel wider. Less code of ours, less security overall.
- *A module `launch` in this crate with `fork`* (what greetd does): it widens the one exception to cover `fork` and the rest, for something the helper does without it.

### D2 Looking up the user: `nix`, only its `user` feature

`User::from_name` and `getgrouplist` of `nix` 0.31.4 (MIT) are safe functions (the `unsafe` is inside `nix`; several versions of it are in the cargo registry of this machine through other dependencies, and whether the workspace already resolves one is to be seen in `Cargo.lock` when it is added). The name looked up is the one PAM returns (`PAM_USER`), and it goes through NSS (sssd, LDAP) as the PAM modules already do in the same process, so it adds no exposure. `systemd-userdbd` over varlink would keep NSS out of our process; not now: more moving parts, and the modules already use NSS. `cargo deny` and `cargo audit` (both in devenv) check it when it is added.

### D3 Hardening the worker: `rustix`, safe, and fail closed

`set_dumpable_behavior(NotDumpable)`, `setrlimit(Core, 0)` and `mlockall(CURRENT | FUTURE)` (all checked to be safe functions in `rustix` 1.1.6), done **before the first answer is read**. If one fails the worker does not handle a password: a lock that fails means the password may be written to swap. The unit grants what `mlockall` needs (`CAP_IPC_LOCK`, `LimitMEMLOCK=infinity`); and since the console and GDM stay, a mistake here cannot lock anyone out. The features of `rustix` to add: `thread` and `mm`, with `process` (already there); the names to be confirmed when it is added.

### D4 Nobody logs in as uid 0

Refused more than once, so that one mistake is not enough: in the PAM stack of the manager (`pam_succeed_if`), in the worker and in the helper. Not a setting.

In the PAM stack it is refused **in `auth`, before any password is looked at**, and again in `account` (security audit M16). With the rule in `account` only, PAM had already said whether the password of root was right: a right one and a wrong one got different answers at the login screen, which is a way to try passwords of root. The rule in `auth` is `required` and not `requisite`: the stack goes on, the password is asked for and the delay of a failure is kept, so that root is told no as anybody with a wrong password is. It comes right after `pam_faildelay` and before anything else; in NixOS its order is below every rule of the system, because some of those are `sufficient` and one that said yes first would end the stack before this rule is read. `crates/sysdeck-entry-worker/tests/pam_stack.rs` holds the four files to it.

### Left for later

- A minimum uid (system accounts that have a shell). It is policy, not mechanism.
- Whether a PAM handle may be moved between threads: not needed.

## Order of the changes

Each its own pull request, so each `unsafe` arrives with its row and its tests:
1. The safe part: `Service`, `UserName`, `Failure` and `AccountFailure` with the table, `Style`, `Reply`, `Conversation`. No FFI.
2. `converse` (U3 to U7) with the by-hand tests, and the layout asserts.
3. The declarations and the states (U1, U2, U8 to U10) with the tests against `pam_wrapper` and the check against the real library.
4. `set_env`, `set_tty`, `env()`.
5. Fuzzing and the job of Miri.
6. Review by someone other than the author, before the crate is used by anything that runs on a real machine.

Outside this crate, and with no `unsafe`: the helper `sysdeck-session-exec` (D1), the hardening of the worker (D3) and the lookup of the user (D2), in the changes of the worker.
