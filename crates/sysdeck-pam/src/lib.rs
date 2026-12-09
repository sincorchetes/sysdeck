//! The binding to PAM of the login manager, and the type that holds what must not linger in
//! memory: [`Secret`].
//!
//! This is the **only crate of ours that may have `unsafe`** (decided 2026-12-09, see
//! `docs/design/login-audit.md`). Here it is denied at the root, so each use has to be allowed on
//! purpose, in the place that needs it, with a `SAFETY` comment saying why it holds. No other
//! crate of ours is meant to have any.
#![deny(unsafe_code)]

mod secret;
mod wipe;

pub use secret::{MAX_SECRET, Secret, TooLong};
