//! The supervisor of the login manager, `sysdeck-entryd` (see `docs/design/login.md`). It listens
//! for the greeter, checks who connects, runs a worker for each connection, one at a time, and
//! brings the greeter back when the worker is done. It links no PAM and **never reads a byte of
//! the conversation**: the connection goes to the worker as it is.
#![forbid(unsafe_code)]

mod host;
mod limit;
mod socket;
mod supervise;

pub use host::SystemHost;
pub use limit::Limit;
pub use socket::{bind, peer_uid};
pub use supervise::{Host, handle};
