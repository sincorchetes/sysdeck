//! What a run says when it ends. The first failure and every failure of the cleanup are **both**
//! kept: the cleanup never hides why the run failed, and the failed run never hides what is left.

use std::path::PathBuf;

use crate::{
    error::RunnerError,
    limits::{Refusal, Space},
    name::SnapshotName,
    receipt::Copied,
    runner::CopyFailure,
    state::State,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Inspect,
    Create,
    Activate,
    Mount,
    Copy,
    Usage,
    Unmount,
    List,
    Find,
    Remove,
    Journal,
}

/// Why a run did not reach `Done`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Nothing was made: the space rules said no.
    Refused(Refusal),
    /// The volume read again is not the one that was pinned (name, uuid, size or kind changed).
    PinChanged,
    /// A step of a runner failed.
    Step(Step, RunnerError),
    Copy(CopyFailure),
    /// The space rules stopped the copy, or the snapshot was no longer valid at its end.
    Space(Space),
    /// The run asked for a move the table refuses: a bug, and the run is never `Done`.
    Internal,
}

/// Something the run made and could not remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resource {
    Mount(PathBuf),
    Snapshot(SnapshotName),
    /// The journal that names the others.
    Journal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub resource: Resource,
    pub why: RunnerError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// `Done`, `Aborted` or `Dirty`. A backup counts as good only on `Done`.
    pub end: State,
    pub cause: Option<Cause>,
    pub left: Vec<Leftover>,
    /// The highest warning seen while the copy ran, if any.
    pub warned: Option<Space>,
    /// What the copy wrote. Only a run that is `Done` may be said to have copied it.
    pub copied: Copied,
}
