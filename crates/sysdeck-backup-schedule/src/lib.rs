//! The calendar of the system backups (`docs/design/backups.md`, "The calendar"). A timer starts
//! the program every hour; for each volume of the list it asks whether a copy is **due**
//! (`sysdeck-backup-state`), and only then whether the destination is **there** (the `probe` of
//! the class that copies: this user cannot read the repository, and the question needs no more),
//! and only then it asks for a run, one volume at a time, because they share one repository.
//!
//! Who writes the record: a run that begins writes its own (`sysdeck-backup-cycle`); what stops
//! before a run begins (the disk is away, it is not the pinned repository, the run was refused)
//! is written here, so that each attempt has exactly one record.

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

mod pass;
mod sockets;
mod world;

/// The socket of the class that copies: where its unit in `packaging/` says it is
/// (`crates/sysdeck-backupd/tests/schedule_units.rs` keeps them together).
pub const CAPTURE_SOCKET: &str = "/run/sysdeck-backup-capture.sock";

pub use pass::{Summary, pass};
pub use sockets::{CaptureSocket, CycleSocket, end_of_run};
pub use sysdeck_backup_state::PROFILE_FILE;
pub use world::{Cycles, Destination, Ran};
