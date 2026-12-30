//! The worker of the login manager: the process that, for one connection of the greeter, runs
//! the conversation with PAM (see `docs/design/login.md`). It is a program of its own so that the
//! supervisor links no PAM and never sees a password.
//!
//! The program (`main.rs`) hardens itself ([`harden`]), runs [`serve`], the conversation up to a
//! user who is in and a session chosen from the catalog, and then [`run_session`], which opens
//! that session, starts it and closes it.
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

mod account;
mod audit;
pub mod cli;
mod dialogue;
pub mod ending;
mod environment;
mod greeter;
mod harden;
mod keyring;
mod launcher;
mod pam;
mod session;

pub use account::{Account, AccountError, Accounts, SystemAccounts, account_of};
pub use audit::{Audited, note};
pub use dialogue::{MAX_ATTEMPTS, Ready, serve};

/// What the worker ends with when its conversation ended with nobody logged in: wrong passwords,
/// or a greeter that left. The supervisor, which never reads the conversation, learns it from
/// this, and makes the next conversations wait when it happens again and again
/// (`sysdeck-entryd`, `limit.rs`; a test holds the two numbers together).
pub const NOBODY_LOGGED_IN: u8 = 3;
/// What it ends with when somebody logged in and the session failed once the greeter had been
/// told to leave (`SessionError::AfterGreeter`): the supervisor starts the greeter again without
/// counting it as a crash, and makes nobody wait, since the password was right.
pub const LOGGED_IN_THEN_FAILED: u8 = 4;
pub use environment::Environment;
pub use harden::{CoreLimit, Process, ThisProcess, harden};
pub use keyring::{HandOver, KeyringLogin, SWITCH, enabled};
pub use launcher::{AfterGreeter, HelperLauncher, Launcher};
pub use pam::{AuthorizedLogin, OpenLogin, Pam, Refusal, SystemPam};
pub use session::{Seat, SessionError, run_session};
