//! The snapshot layer of the Backups module for ZFS (`docs/design/backups.md`, "ZFS"). It is the
//! **model**: the commands as a closed grammar (`argv`), the parsers of what they print (`parse`), a
//! runner over a command layer that is a trait (`runner`, `exec`), a run with an unconditional
//! cleanup (`cycle`) and a sweep that touches only what is ours (`sweep`). It has no privileges and
//! starts no process: the real command layer, the units that give it `CAP_SYS_ADMIN` and the device
//! `/dev/zfs` come in later steps, each in its own unit.
//!
//! What it never does: a recursive snapshot or destroy, a destroy of anything that is not a snapshot
//! with our exact name, our marker and the guid that was seen, or a mount that is not read-only.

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

mod argv;
mod cycle;
mod exec;
// A stand-in for the tests, held in memory: it may count and index as a test does.
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod fake;
mod parse;
mod report;
mod runner;
mod snapshot;
mod sweep;

pub use argv::{Call, HOLD_TAG, MARKER, MOUNT_OPTIONS, Tool};
pub use cycle::{Config, Cycle, Limits, Request};
pub use exec::{Exec, ExecError, FakeExec, Output};
pub use fake::FakeZfs;
pub use parse::{
    CanMount, Inspection, Listing, MOST_LINES, MOST_OUTPUT, ParseError, holds, inspection, listing,
};
pub use report::{Cause, Leftover, Refusal, Report, Resource};
pub use runner::{CommandRunner, ZfsRunner};
pub use snapshot::{SnapRef, Snapshot};
pub use sweep::{Kept, SweepReport, Sweeper};
