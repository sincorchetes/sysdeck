//! The supervisor of the login manager, `sysdeck-entryd` (see `docs/design/login.md`). It listens
//! for the greeter, checks who connects, runs a worker for each connection, one at a time, and
//! brings the greeter back when the worker is done. It links no PAM and **never reads a byte of
//! the conversation**: the connection goes to the worker as it is.
#![forbid(unsafe_code)]

pub mod cli;
mod host;
mod limit;
mod socket;
mod supervise;
mod watch;

pub use host::{SYSTEMCTL, SystemHost};
pub use limit::{Ended, Limit};
pub use socket::{arrives, bind, peer_uid};
pub use supervise::{Host, NOBODY_LOGGED_IN, handle};
pub use watch::Watch;
