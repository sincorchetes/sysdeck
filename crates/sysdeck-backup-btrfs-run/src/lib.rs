//! The real command layer of the Btrfs backups and what holds it to what root listed. It is what the two
//! units with the capability run (`docs/design/backups.md`, "Btrfs, X3b"); the model above it,
//! `sysdeck-backup-btrfs`, starts no process.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod allowed;
mod exec;
mod host;
mod rooted;

pub use allowed::{Allowed, load_subvolumes};
pub use exec::{Deadlines, RealExec};
pub use host::RealHost;
pub use rooted::Rooted;
