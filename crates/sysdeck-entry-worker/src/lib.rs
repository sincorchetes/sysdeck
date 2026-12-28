//! The worker of the login manager: the process that, for one connection of the greeter, runs
//! the conversation with PAM (see `docs/design/login.md`). It is a program of its own so that the
//! supervisor links no PAM and never sees a password.
//!
//! The program (`main.rs`) hardens itself ([`harden`]), runs [`serve`], the conversation up to a
//! user who is in and a session chosen from the catalog, and then [`run_session`], which opens
//! that session, starts it and closes it.
#![forbid(unsafe_code)]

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
pub use environment::Environment;
pub use harden::{CoreLimit, Process, ThisProcess, harden};
pub use keyring::{HandOver, KeyringLogin, SWITCH, enabled};
pub use launcher::{AfterGreeter, HelperLauncher, Launcher};
pub use pam::{AuthorizedLogin, OpenLogin, Pam, Refusal, SystemPam};
pub use session::{Seat, SessionError, run_session};
