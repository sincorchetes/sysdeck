//! The worker of the login manager: the process that, for one connection of the greeter, runs
//! the conversation with PAM (see `docs/design/login.md`). It is a program of its own so that the
//! supervisor links no PAM and never sees a password.
//!
//! Built so far: the conversation, up to a user who is in and a session chosen from the catalog.
//! Opening the session and starting it, the hardening of the process and the program itself are
//! the next changes.
#![forbid(unsafe_code)]

mod dialogue;
mod greeter;
mod pam;

pub use dialogue::{MAX_ATTEMPTS, Ready, serve};
pub use pam::{Pam, Refusal, SystemPam};
