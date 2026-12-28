//! The commands under `sysdeck-backup-snap` (`docs/design/backups.md`, "Snapshot runs"): what
//! `SnapshotRunner`, `Inventory`, `Journal` and `Liveness` mean on a real machine with LVM.
//!
//! Everything a program prints is untrusted: each command has a deadline and a cap on its output,
//! each row is parsed against the types of `sysdeck-backup-snap` and a bad one is skipped or an
//! error, never a panic; what a command said is dropped, only a closed [`RunnerError`] goes up.
//! No shell, no free text in an argument: names are `LvmName` and `SnapshotName`, sizes are
//! numbers, options come from `mount_options`.
//!
//! This library holds no capability by itself: the units that run it (a later step) give
//! `CAP_SYS_ADMIN` to the two classes that need it.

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

mod allowed;
mod exec;
mod files;
mod inventory;
mod journal;
mod lock;
mod lvs;
mod mountinfo;
mod runner;

pub use allowed::{Allowed, load as load_volumes};
pub use exec::Exec;
pub use journal::FileJournal;
pub use lock::{FlockLiveness, RunLock};
pub use lvs::{Row, parse_rows, tenths};
pub use mountinfo::{Mount, parse_mountinfo};
pub use runner::LvmRunner;
