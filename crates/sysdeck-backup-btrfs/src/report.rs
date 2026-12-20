//! What a run says of itself: how it ended and what it could not give back.

use sysdeck_backup_snap::{Copied, CopyFailure, RunnerError};

/// Why a run did not begin: what the subvolume and its file system are, as they were read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// What is at that path is not a subvolume.
    NotASubvolume,
    /// The file system is mounted read-only.
    ReadOnlyFilesystem,
    /// A disk of the file system is not there.
    DeviceMissing,
    /// It has subvolumes inside it: the snapshot would hold an empty folder for each.
    NestedSubvolumes,
    /// It has another Btrfs mounted inside it: the same.
    MountedInside,
    /// Less room than the limit says.
    NoSpace,
    /// No room for metadata, which is what a snapshot is made of.
    NoMetadataSpace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Refused(Refusal),
    /// The subvolume or the snapshot is not the one that was pinned.
    Changed,
    /// A subvolume or a mount appeared inside the subvolume while the snapshot was made.
    NestedAppeared,
    /// A command that could not be asked.
    Inspect,
    /// The top level could not be mounted.
    Top,
    Create,
    Mount,
    Copy(CopyFailure),
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    Mount,
    Snapshot,
    Top,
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
