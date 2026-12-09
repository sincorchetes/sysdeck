//! The binding to PAM of the login manager, and the type that holds what must not linger in
//! memory: [`Secret`].
//!
//! This is the **only crate of ours that may have `unsafe`** (decided 2026-12-09, see
//! `docs/design/login-audit.md`). Here it is denied at the root, so each use has to be allowed on
//! purpose, in the place that needs it, with a `SAFETY` comment saying why it holds. No other
//! crate of ours is meant to have any.
#![deny(unsafe_code)]

mod conversation;
// Not used by anything yet: the next change calls it from `pam_start`.
#[allow(
    dead_code,
    reason = "used by the next change, which starts a PAM transaction"
)]
mod converse;
mod failure;
mod name;
mod secret;
mod wipe;

pub use conversation::{Conversation, Reply, Style};
pub use failure::{AccountFailure, AccountKind, Failure, Kind, Step};
pub use name::{InvalidName, MAX_SERVICE, MAX_USER, Service, UserName};
pub use secret::{MAX_SECRET, Secret, TooLong};
