//! The supervisor of the login manager, `sysdeck-entryd` (see `docs/design/login.md`). It listens
//! for the greeter, checks who connects, runs a worker for each connection, one at a time, and
//! brings the greeter back when the worker is done. It links no PAM and **never reads a byte of
//! the conversation**: the connection goes to the worker as it is.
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
mod host;
mod limit;
mod socket;
mod supervise;
mod watch;

pub use host::{SYSTEMCTL, SystemHost};
pub use limit::{Ended, Limit};
pub use socket::{arrives, bind, peer_uid};
pub use supervise::{Host, LOGGED_IN_THEN_FAILED, NOBODY_LOGGED_IN, handle};
pub use watch::Watch;
