//! What a run says of itself: how it ended and what it could not give back.

use sysdeck_backup_snap::{Copied, CopyFailure, RunnerError};

/// Why a run did not begin: what the dataset is, as it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A volume (`zvol`) or anything that is not a file system.
    NotAFilesystem,
    /// `canmount=off`: it has no files of its own.
    NotMountable,
    /// It is encrypted and its key is not loaded: a snapshot of it cannot be read.
    KeyUnavailable,
    /// Less room than the limit says.
    NoSpace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Refused(Refusal),
    /// The dataset or the snapshot is not the one that was pinned.
    Changed,
    /// A command that could not be asked.
    Inspect,
    Create,
    Hold,
    Mount,
    Copy(CopyFailure),
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    Mount,
    Hold,
    Snapshot,
}

/// What could not be given back, and why. The sweep takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leftover {
    pub resource: Resource,
    pub why: RunnerError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// `Ok` is what the copy made; a run that failed says why and made nothing that counts.
    pub outcome: Result<Copied, Cause>,
    pub left: Vec<Leftover>,
}

impl Report {
    /// It ended well and left nothing.
    pub fn clean(&self) -> bool {
        self.outcome.is_ok() && self.left.is_empty()
    }
}
