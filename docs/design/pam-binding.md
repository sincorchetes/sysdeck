# The binding to PAM (`sysdeck-pam`)

The design of the code that talks to Linux-PAM, written **before** the code so that each line of `unsafe` can be checked against the reason it is allowed. The requirements it answers are in `docs/design/login-audit.md` (R-numbers there are the findings, "requirement n" the list at its end); where it sits in the login manager is in `docs/design/login.md`. The rules of `AGENTS.md` still apply, and its one exception to "no `unsafe` of ours" is this crate.

Everything about Linux-PAM below was read in its headers and manual pages (`libpam/include/security/_pam_types.h`, `pam_appl.h`, `pam_start.c`, `pam_end.c`, `pam_item.c`, `doc/man`) at commit `5179235`, and is marked when it is not.

## What it is and is not

- **Is:** the application side of PAM for one login: start a transaction, answer what PAM asks, authenticate, check the account, open a session, read the environment PAM built, close it. Linux-PAM only; `compile_error!` on any other system. 64-bit only (the layouts below are checked for it).
- **Is not:** a conversation with a screen (the manager supplies one through a trait), a way to start the session as the user (see "Open decisions"), or a PAM module. No `pam_chauthtok`: an expired password is refused with a message (not in the first version). No `libpam_misc`: nothing in it is needed and one library less is linked. No `bindgen` and no `build.rs`: the few declarations are written by hand and checked by tests.

## The public API

A login is a value whose type says how far it has got, so a call out of order does not compile (requirement 1). Every step takes the login **by value** and gives back the next, or an error that has already ended it.

```text
start(service, user, conversation) ─▶ Login<Fresh>
Login<Fresh>       ─ authenticate()   ─▶ Login<Authenticated>   or Failure
Login<Authenticated> ─ check_account() ─▶ Login<Authorized>      or AccountFailure
Login<Authorized>  ─ open_session()   ─▶ OpenSession             or Failure
OpenSession        ─ close()          ─▶ ()                      (also on drop)
```

- `Service` and `UserName` are checked values (no NUL, not empty, no control character, at most 256 bytes), never bare strings: a NUL would cut the name PAM sees.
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
pub enum Style { Visible, Secret, Info, Error }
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

An unknown user and a wrong password are the same kind, `Rejected`, from the same step: the binding cannot add a difference (audit M-1). Only after authentication can the account be told apart, which is the user's own information.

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
- `pam_end(handle, status)` takes **the last status PAM returned**, which the modules' cleanup functions read. The login keeps it and the guard passes it.

## The `unsafe`, one by one

Every use is in `ffi.rs` or `converse.rs`, `#[allow(unsafe_code)]` on the smallest item that needs it, with a `SAFETY` comment that is the row of this table. A reviewer's job is to check each row against the code.

| # | Where | What | Why it holds |
| --- | --- | --- | --- |
| U1 | `extern "C"` block | Declares the PAM functions | The signatures are those of `pam_appl.h`; types are `c_int`, `c_char`, `c_uint` of `std::ffi`. Checked at link time by name only: see "Tests" for the rest |
| U2 | each call of a PAM function | Passes the handle and strings | The handle came from a successful `pam_start`, is non-null and has not been ended: the states and the `Drop` guard are the only way to hold it. Strings are `CString`s that outlive the call |
| U3 | `converse` | Reads `msg[i]` and `msg_style` | `num_msg` is checked to be 1 to 32 and the array and the output pointer to be non-null before anything is read; each `msg[i]` is checked non-null |
| U4 | `converse` | Reads the text with `CStr::from_ptr` | PAM guarantees a NUL-terminated string. It cannot be checked without reading it, so the contract is trusted; a text longer than 512 bytes is then refused as the conversation error |
| U5 | `converse` | Turns `appdata_ptr` into `&mut Box<dyn Conversation>` | The pointer is the one `start` made from a box the login owns; only this callback uses it, and only during a PAM call made through `&mut self` of the login, in one thread, so there is no other reference |
| U6 | `converse` | `calloc` the responses and each answer, `free` them | Sizes are checked (32 × 16 bytes; at most 513 bytes an answer). On success PAM owns them and frees them (`_pam_drop_reply`). On any error everything allocated is **wiped and freed** here, and `*resp` is left as it was |
| U7 | `converse` | `catch_unwind` around the call into the manager | A panic must not cross `extern "C"`. It becomes `PAM_CONV_ERR`, with U6's cleanup |
| U8 | `user()` | `pam_get_item(PAM_USER)` result to `CStr` | The pointer is inside the handle and valid until the next PAM call; it is copied before any |
| U9 | `env()` | Walks and frees the `pam_getenvlist` array | A NULL-terminated array of `malloc`'d strings, which the caller frees; each string and then the array are freed, after being copied |
| U10 | `Drop` of the guard | `pam_close_session`, `pam_setcred(DELETE_CRED)`, `pam_end(status)` | Runs once (a flag), in this order, only for what was opened; errors are ignored there because there is nobody to tell, and the guard of a login that never opened a session only calls `pam_end` |

There is no `unsafe impl` (no `Send`, no `Sync`), no `transmute`, no pointer arithmetic outside U3 and U9, and no `unsafe` in the public API.

## The session sequence

`open_session` does what `login`, OpenSSH and `pam-client2` do (audit U-1), undoing each step if the next fails: `pam_setcred(ESTABLISH_CRED)`, `pam_open_session`, `pam_setcred(REINITIALIZE_CRED)`. The returned `OpenSession` holds the login: while it lives the PAM session is open, and the process that holds it is the one `pam_systemd` registered as leader (audit M-8). It must outlive the session; dropping it closes it.

## Tests

1. **Safe parts, unit:** the checked names, the error table (every code of the table, and the ones not in it), the refusal of styles 5 and 7.
2. **The callback, called by hand.** `converse` is an ordinary `extern "C"` function that does not need `libpam`, so the tests build `pam_message` arrays and call it: 0, 1, 32 and 33 messages; a negative count; null pointers; a text of 512 and of 513 bytes; each style; a handler that panics, that cancels and that answers 512 and 513 bytes; what is allocated is freed on every error path and **wiped**. The cleanup is a function that takes the function that frees as a parameter, so a test passes one that checks the bytes are zero before releasing them: a buffer cannot be read after it is freed.
3. **Miri** runs the callback tests, in a nightly job. Its support for `calloc` and `free` is to be confirmed when the job is written.
4. **Layouts against the real library.** A test, run where `libpam` and its headers are, compiles a few lines of C with `cc` that print `sizeof` and `offsetof` of the three structs and the values of the constants used, and compares them with ours. A wrong declaration fails there, not in a login.
5. **The whole flow with `pam_wrapper`** (`LD_PRELOAD=libpam_wrapper.so PAM_WRAPPER=1 PAM_WRAPPER_SERVICE_DIR=...`, no root): `pam_matrix` for a right and a wrong password and an unknown user; `pam_chatty` for many info and error messages; a conversation that cancels; a failure in each step; drop at each state, checking that `pam_end` and the session close ran (a test module records them).
6. **Fuzzing of the callback** with arbitrary arrays of messages (`cargo-fuzz`, nightly), once the unit tests of 2 are green.
7. **Mutation tests** on the safe parts and the callback. A mutant that removes a wipe or a bound must be caught by 2.
8. **The virtual machine**, for what `pam_wrapper` cannot do: `pam_systemd` (the session in logind, its scope and the cgroup of the process that opened it), `pam_selinux`, `pam_loginuid`, `pam_faillock`.

## Open decisions

- **D1 Starting the session as the user.** It needs `fork`, `initgroups`, `setgid`, `setuid`, `setsid` and `PR_SET_PDEATHSIG`, which are `unsafe` in Rust, and it is not PAM. Options: (a) a module `launch` of this crate, inside the same exception; (b) a second crate with its own exception; (c) `std::process::Command` with `uid` and `gid`, which cannot set the supplementary groups (`CommandExt::groups` is unstable) and so would leave the user without their groups. **Recommended: (a)**, with its own table of `unsafe` and its own design note before its code, so that there is one exception and one review. Not decided here.
- **D2 Looking up the user** (`getpwnam`, which goes through NSS: sssd, LDAP). It needs a safe wrapper from a dependency (`nix` or `uzers`), each to be checked with `cargo deny` and `cargo audit` and for its own `unsafe`. Decided when the worker is written.
- **D3 Hardening the worker** (`PR_SET_DUMPABLE 0`, `RLIMIT_CORE 0`, locked memory). `rustix` offers `setrlimit` and the dumpable flag in safe functions; whether it does for `mlockall` without `unsafe` is to be checked. Not part of this crate.

## Order of the changes

Each its own pull request, so each `unsafe` arrives with its row and its tests:
1. The safe part: `Service`, `UserName`, `Failure` and `AccountFailure` with the table, `Style`, `Reply`, `Conversation`. No FFI.
2. `converse` (U3 to U7) with the by-hand tests, and the layout asserts.
3. The declarations and the states (U1, U2, U8 to U10) with the tests against `pam_wrapper` and the check against the real library.
4. `set_env`, `set_tty`, `env()`.
5. Fuzzing and the job of Miri.
6. Review by someone other than the author, before the crate is used by anything that runs on a real machine.
