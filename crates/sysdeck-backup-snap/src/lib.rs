//! The snapshot layer of the Backups module, for LVM (`docs/design/backups.md`, "Snapshot runs").
//!
//! This crate is the **model**: the run as a state machine whose cleanup is unconditional, the
//! sizing and space rules, the names that mark a snapshot as ours, and fakes for the tests of
//! its callers. It has no privileges, runs no command and opens no file: the commands of LVM and
//! mount, the journal in `/run` and the copy are traits ([`SnapshotRunner`], [`Journal`],
//! [`Capture`]) that later steps implement, each in its own unit. Everything that comes from
//! outside is checked before it is kept and a failure is a closed error, never a panic.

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

mod btrfs_name;
mod cycle;
mod error;
// Stand-ins for the tests, held in memory: they may count as a test does.
#[allow(clippy::arithmetic_side_effects)]
mod fake;
mod inventory;
mod limits;
mod mount;
mod name;
mod receipt;
mod report;
mod runner;
mod source;
mod state;
mod sweep;
mod volume;
mod volumes;

pub use btrfs_name::{BTRFS_PREFIX, FsUuid, SubvolumePath};
pub use cycle::{Config, Cycle, Request};
pub use error::{RunnerError, SnapError};
pub use fake::{FakeCapture, FakeLive, FakeRunner, MemoryJournal};
pub use inventory::{Inventory, Liveness, Seen};
pub use limits::{GIB, Limits, PoolUse, Refusal, Space, Tenths, Usage, Verdict};
pub use mount::options as mount_options;
pub use name::{LvmName, PREFIX, RunId, SnapshotName, TAG};
pub use receipt::{Copied, Receipt};
pub use report::{Cause, Leftover, Report, Resource, Step};
pub use runner::{Capture, CopyFailure, Journal, Owned, SnapshotRunner};
pub use source::{Source, ZFS_PREFIX, ZfsName};
pub use state::{State, Walk};
pub use sweep::{Kept, MAX_JOURNALS, MAX_SEEN, SweepError, SweepReport, Sweeper};
pub use volume::{FsKind, Inspection, Layer, LvRef, LvUuid, Plan, SnapRef};
pub use volumes::{MAX_VOLUMES, VolumeList};
