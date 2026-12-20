//! The real command layer of the ZFS backups and the list of datasets that its snapshot class is
//! held to. It is what the two units with `/dev/zfs` run (`docs/design/backups.md`, "ZFS, B3b");
//! the model above it, `sysdeck-backup-zfs`, starts no process.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod allowed;
mod exec;
mod rooted;

pub use allowed::{Allowed, load_datasets};
pub use exec::{Deadlines, RealExec};
pub use rooted::Rooted;
