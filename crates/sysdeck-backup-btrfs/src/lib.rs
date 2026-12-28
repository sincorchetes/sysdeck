//! The snapshot layer of the Backups module for Btrfs (`docs/design/backups.md`, "Btrfs, X2"). It is
//! the **model**: the commands as a closed grammar (`argv`), the parsers of what they print
//! (`parse`, over the text that `btrfs-progs` 7.3 prints: it has no JSON for `subvolume` or for
//! `filesystem usage`), a runner over a command layer that is a trait (`command`, `exec`), a run with
//! an unconditional cleanup (`cycle`) and a sweep that touches only what is ours (`sweep`). It has no
//! privileges and starts no process.
//!
//! What it never does: a snapshot of a subvolume that has another one inside it, or another file
//! system mounted inside it (the snapshot would hold an empty folder where that is); a snapshot over
//! a name that is already there (`btrfs` would make it **inside** it); a delete of anything that is
//! not one read-only snapshot of ours, in our folder, with the identity that was seen; a mount of
//! the top level or of a snapshot that is not read as it was seen.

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
mod command;
mod cycle;
mod exec;
// Stand-ins for the tests, held in memory: they may count and index as a test does.
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod fake;
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod fake_runner;
mod ids;
mod parse;
mod read_only;
mod report;
mod runner;
mod sweep;

pub use argv::{Call, DIR, MOUNT_OPTIONS, TOP_OPTIONS, Tool};
pub use command::CommandRunner;
pub use cycle::{Config, Cycle, Limits, Request};
pub use exec::{Exec, ExecError, FakeExec, FakeHost, Host, HostError, Output};
pub use fake::{Change, FakeBtrfs};
pub use ids::{Pin, SnapRef, SubvolUuid};
pub use parse::{
    Flags, Listed, MOST_LINES, MOST_OUTPUT, ParseError, Show, Usage, devices, fs_uuid, listing,
    mounts_inside, show, usage,
};
pub use report::{Cause, Leftover, Refusal, Report, Resource};
pub use runner::{BtrfsRunner, Inspection, Mounted};
pub use sweep::{Kept, SweepReport, Sweeper};
