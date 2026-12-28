//! The binding to PAM of the login manager, and the type that holds what must not linger in
//! memory: [`Secret`].
//!
//! This is the **only crate of ours that may have `unsafe`** (decided 2026-12-09, see
//! `docs/design/login-audit.md`). Here it is denied at the root, so each use has to be allowed on
//! purpose, in the place that needs it, with a `SAFETY` comment saying why it holds. No other
//! crate of ours is meant to have any.
#![deny(unsafe_code)]
// What can panic or wrap is refused when the crate is built (L11 of
// `docs/design/security-audit.md`): this code runs as root before anybody is logged in, part of
// it inside a call of a library in C. The one place that counts what is in memory says so and
// is allowed its sums by name (`envlist::take`). The tests may.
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

mod conversation;
mod converse;
mod envlist;
mod failure;
mod ffi;
mod login;
mod name;
mod raw;
mod secret;
mod session;
mod wipe;

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod testing;

/// The entry of the fuzzer (`fuzz/`). It exists only in a build made by `cargo fuzz`.
#[cfg(fuzzing)]
pub fn fuzz_converse(data: &[u8]) {
    converse::fuzzing::run(data);
}

pub use conversation::{Conversation, Reply, Style};
pub use envlist::{EnvVar, MAX_ENV_ENTRIES, MAX_ENV_ENTRY};
pub use failure::{AccountFailure, AccountKind, Failure, Kind, Step};
pub use login::{Authenticated, Authorized, Fresh, Login, start};
pub use name::{
    EnvName, EnvValue, InvalidName, MAX_ENV_NAME, MAX_ENV_VALUE, MAX_SERVICE, MAX_TTY, MAX_USER,
    Service, TtyName, UserName,
};
pub use secret::{MAX_SECRET, Secret, TooLong};
pub use session::OpenSession;
