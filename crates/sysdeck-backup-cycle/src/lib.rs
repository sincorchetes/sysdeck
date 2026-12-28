//! The driver of a backup run (`docs/design/backups.md`, "The unit of the run"). It holds no
//! capability: everything that needs one is asked of the two classes over their sockets, with the
//! `Cycle` and the `Sweeper` of `sysdeck-backup-snap` written against the traits that the
//! sockets implement. What is in this crate is the glue, in the order that matters: **the lock of
//! the run first**, then the volume against the list of root's, then the pin, then the run.
//!
//! Until the class that reads a snapshot exists, a run is a trial: it makes the snapshot, mounts
//! it, checks it, unmounts it and removes it, and copies nothing. Its last line says so.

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

mod btrfs_run;
pub mod cli;
mod driver;
mod history;
mod id;
mod paths;
mod quiesce;
mod ran;
mod run;
mod swept;
mod zfs_run;

pub use btrfs_run::{
    SweepBtrfs, classes as btrfs_classes, config as btrfs_config, summary as btrfs_summary,
    sweep_btrfs,
};
pub use driver::{
    classes, config, status, summary, sweep, sweep_zfs, zfs_classes, zfs_config, zfs_summary,
};
pub use id::fresh_run;
pub use paths::Paths;
pub use quiesce::{Freezer, Froze, Hold, Need, Quiesced, SocketFreezer, Stop, Thawed, need};
pub use ran::Ran;
pub use run::{Trial, run_cycle, succeeded};
pub use swept::swept;
