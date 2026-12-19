//! What maintenance reports about the snapshots of backups that lost something.

use crate::{id::SnapshotId, retention::PruneSummary, retention::Skip};

/// What `settle_incomplete` did with each snapshot that was noted as incomplete. An entry leaves
/// the list only when its snapshot was forgotten or is no longer in the repository; every other
/// outcome (a guard, a run that holds the repository, a failure) keeps it for the next time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    pub forgotten: Vec<SnapshotId>,
    /// Not in the repository any more (somebody forgot it).
    pub gone: Vec<SnapshotId>,
    pub kept: Vec<SnapshotId>,
}

/// What `prune` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pruned {
    Done(PruneSummary),
    /// A guard failed; nothing was deleted.
    Skipped(Skip),
}
