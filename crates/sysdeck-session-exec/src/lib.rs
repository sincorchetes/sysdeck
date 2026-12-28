//! `sysdeck-session-exec`: the step between the worker of the login manager and the session of the
//! user. The worker runs it as root; it drops to the user and replaces itself with the session.
//!
//! This is why it exists (decision D1 of `docs/design/pam-binding.md`): dropping privileges needs
//! a process that is not the one holding the PAM session, because that one stays root to close
//! the session afterwards. The usual way is `fork`, which is `unsafe` in Rust. Here the worker
//! starts this program with `Command::spawn` and the program replaces itself with `Command::exec`,
//! so there is no `fork` of ours and no `unsafe` at all.
//!
//! What it checks before it runs anything as the user, and what it refuses:
//! - It is root, and the user is not: nobody is logged in as uid 0 (D4).
//! - It was not handed a descriptor it was not meant to have: a leak into a session is a classic
//!   mistake of logins, and here it stops the login instead of going unseen.
//! - After dropping it **checks** that the real, effective and saved ids are the user's, that the
//!   groups are exactly theirs, and that it cannot become root again. If any check fails nothing
//!   is run.
//! - The session does not write where the login manager does: after the drop it opens a stream
//!   of the journal of its own, which journald has as the user's, and the session gets that as
//!   its output. If it cannot, nothing is run ([`journal`]).
//!
//! The logic is in [`run`], against the [`System`] trait, so that a test can see the order of the
//! steps and the checks with a system that fakes the calls (dropping privileges for real needs
//! root, and is for the virtual machine). [`os::Os`] is the real one.
#![forbid(unsafe_code)]
// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

pub mod cli;
pub mod error;
pub mod input;
pub mod journal;
pub mod os;
pub mod request;
pub mod run;
pub mod system;

pub use error::Error;
pub use request::{MAX_ENV_BYTES, Request};
pub use run::run;
pub use system::{Account, Ids, System};
