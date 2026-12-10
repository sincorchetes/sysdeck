//! The worker of the login manager: the process that, for one connection of the greeter, runs
//! the conversation with PAM (see `docs/design/login.md`). It is a program of its own so that the
//! supervisor links no PAM and never sees a password.
//!
//! Built so far: [`serve`], the conversation up to a user who is in and a session chosen from
//! the catalog, and [`run_session`], which opens that session, starts it and closes it. The
//! hardening of the process and the program itself are the next changes.
#![forbid(unsafe_code)]

mod account;
mod dialogue;
mod environment;
mod greeter;
mod launcher;
mod pam;
mod session;

pub use account::{Account, AccountError, Accounts, SystemAccounts, account_of};
pub use dialogue::{MAX_ATTEMPTS, Ready, serve};
pub use environment::Environment;
pub use launcher::{HelperLauncher, Launcher};
pub use pam::{AuthorizedLogin, OpenLogin, Pam, Refusal, SystemPam};
pub use session::{Seat, SessionError, run_session};
