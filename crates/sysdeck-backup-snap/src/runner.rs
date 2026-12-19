//! The three things a run is written against. The real ones (commands of LVM and mount, the
//! backup of the repository, a file in `/run`) are later steps, each in its own process; the
//! tests use the fakes.

use std::path::Path;

use crate::{
    error::RunnerError,
    limits::Usage,
    name::{LvmName, RunId, SnapshotName},
    receipt::Copied,
    volume::{Inspection, LvRef, Plan, SnapRef},
};

/// The command layer: one method per command, each bounded and with its own deadline.
pub trait SnapshotRunner {
    /// A live read of the origin: its uuid, size, file system, kind and the free space.
    fn inspect(&mut self, origin: &LvRef) -> Result<Inspection, RunnerError>;
    /// `lvcreate -s`, read-only, with the tag. Returns the snapshot with its uuid.
    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError>;
    /// `lvchange -ay -K`: a thin snapshot is made with skip-activation.
    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError>;
    /// Read-only, in a private namespace, with `options`.
    fn mount(&mut self, snap: &SnapRef, at: &Path, options: &str) -> Result<(), RunnerError>;
    fn usage(&mut self, snap: &SnapRef) -> Result<Usage, RunnerError>;
    /// `Gone` when nothing is mounted there.
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError>;
    /// Only a snapshot that carries our name, our tag and this uuid. `Busy` while it is mounted,
    /// `Gone` when it is not there.
    fn remove(&mut self, snap: &SnapRef) -> Result<(), RunnerError>;
}

/// The copy of the mounted snapshot: the other unit, the one that reads untrusted files.
pub trait Capture {
    /// Copies `from`. `go_on` is asked as the copy goes: `false` means stop now. `Ok` is the
    /// receipt of what was written, or `Copied::Nothing` when a trial writes nothing.
    fn copy(&mut self, from: &Path, go_on: &mut dyn FnMut() -> bool)
    -> Result<Copied, CopyFailure>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFailure {
    Failed,
    /// The copy finished but lost something (a file it could not read): its snapshot is not a
    /// copy of the volume, and it was forgotten or is told apart.
    Incomplete,
    /// The copy could not read the volume at all: it has no permission.
    Unreadable,
    /// The repository is held by another run.
    Busy,
    /// The copy would not begin: what it was asked is not what its own files say.
    Refused,
    /// `go_on` said stop.
    Stopped,
}

/// What a run owns, written **before** the action that makes it, so that a crash leaves the
/// names to look for. The sweep (the next step) goes by this and by the name and tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned {
    pub vg: LvmName,
    pub snapshot: SnapshotName,
    pub mount: Option<std::path::PathBuf>,
}

/// `/run/sysdeck-backup/<run id>.state`, atomically written. Failing to write it means the run
/// does not act: nothing may be made that the journal does not name.
pub trait Journal {
    fn record(&mut self, run: RunId, owned: &Owned) -> Result<(), RunnerError>;
    fn clear(&mut self, run: RunId) -> Result<(), RunnerError>;
    /// The entries there are, for the housekeeping of the sweep: bounded by the implementation,
    /// and what they name is never a reason to act on a volume.
    fn list(&mut self) -> Result<Vec<(RunId, Owned)>, RunnerError>;
}
