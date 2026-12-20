//! The one trait the rest of the Backups module is written against.

use std::io::Write;

use crate::{
    error::RepoError,
    id::{NodeId, SnapshotId},
    incomplete::{Pruned, Settled},
    info::{CheckReport, CheckScope, Listing, NodeInfo, NodeListing, SnapshotInfo},
    password::Password,
    path::TreePath,
    retention::{Forgotten, KeepPolicy, Planned, RepoPin, Retention, RetentionPlan},
    spec::BackupSpec,
};

/// An open repository. Making or opening one (a password, a folder) is the constructor of each
/// implementation; everything after is here.
///
/// **There is no restore.** A restore writes untrusted names, modes and owners to a disk and is
/// its own hardened code in its own step (`docs/design/backups.md`, "Restore"); this trait only
/// reads what is in a snapshot, through [`list_dir`](Self::list_dir), [`node`](Self::node) and
/// [`copy_file`](Self::copy_file) (and [`read_file_at`](Self::read_file_at) for a piece).
pub trait Repository {
    /// The pin of this repository as it is now: its id and the device of its folder. The caller
    /// stores it when the repository is made and passes it back to retention.
    fn pin(&self) -> RepoPin;

    /// Reads `spec.root()` and writes a snapshot. A failed backup writes no snapshot. A backup
    /// that the library finished while it lost something (it skips a file it cannot read and
    /// says so only in its log) is `Incomplete`: its snapshot is forgotten again, or, if that
    /// could not be done, left and told.
    fn backup(&mut self, spec: &BackupSpec) -> Result<SnapshotInfo, RepoError>;

    /// Every snapshot, oldest first; more than `MAX_SNAPSHOTS` is `TooMany`.
    fn snapshots(&self) -> Result<Vec<SnapshotInfo>, RepoError>;

    /// What `policy` would forget now, after the guards of retention: the repository is the
    /// pinned one, its marker is there, its device is the pinned one, nobody holds a lock and
    /// the structural check passes. A failed guard is `Planned::Skipped`, never an error that
    /// a caller could retry into a delete. Reads only.
    fn plan_retention(&self, policy: &KeepPolicy, pin: &RepoPin) -> Result<Planned, RepoError>;

    /// Forgets the snapshots of `plan` and prunes what no snapshot uses. The guards run again
    /// and the plan is computed again first; if the snapshots to forget are not exactly the
    /// plan's, nothing is deleted (`Skip::PlanChanged`).
    fn apply_retention(&mut self, plan: &RetentionPlan) -> Result<Retention, RepoError>;

    /// Forgets one snapshot and nothing else (no prune), under the guards of retention that do
    /// not depend on a policy: the pinned id, the marker, the device and no foreign lock. It
    /// holds the repository alone, so a run that holds it is `Busy`; an id that is not there is
    /// `NotFound`.
    fn forget(&mut self, id: &SnapshotId, pin: &RepoPin) -> Result<Forgotten, RepoError>;

    /// The snapshots of backups that lost something and could not be forgotten when they ended:
    /// they are noted in the repository, and they are not backups.
    fn incomplete(&self) -> Result<Vec<SnapshotId>, RepoError>;

    /// Forgets each of those, one at a time, under the guards of [`forget`](Self::forget). An
    /// entry leaves the list only when its snapshot was forgotten or is no longer there.
    fn settle_incomplete(&mut self, pin: &RepoPin) -> Result<Settled, RepoError>;

    /// Removes the data that no snapshot uses (what a backup that was cut leaves, and what a
    /// forget leaves), holding the repository alone and under the guards of retention, the
    /// structural check included. It forgets nothing. `Busy` if a run holds the repository.
    fn prune(&mut self, pin: &RepoPin) -> Result<Pruned, RepoError>;

    /// Checks the structure and, for `CheckScope::ReadData`, a random subset of the data. A
    /// damaged repository is a report with `errors`; `Err` means the check could not run.
    fn check(&self, scope: CheckScope) -> Result<CheckReport, RepoError>;

    /// The entries of a folder of a snapshot (`TreePath::root()` is the top).
    fn list_dir(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<Listing, RepoError>;

    /// Up to `len` (at most `MAX_READ_BYTES`) bytes of a file from `offset`; past the end is
    /// empty. Every blob is verified against its hash as it is read.
    fn read_file_at(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, RepoError>;

    /// What the record of one entry says (`TreePath::root()` is the top folder), for the program that
    /// writes it back. A path that is not in the snapshot is `NotFound`.
    fn node(&self, snapshot: &SnapshotId, path: &TreePath) -> Result<NodeInfo, RepoError>;

    /// The entries of a folder with the whole record of each (`node` for all of them at once), cut at
    /// `MAX_ENTRIES_PER_DIR` like `list_dir`, with the names that are not plain hidden and counted.
    fn list_nodes(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<NodeListing, RepoError>;

    /// Writes the whole content of a file into `out`, in pieces of at most `MAX_READ_BYTES`, every
    /// blob verified against its hash as it is read. **What was confirmed is checked as it is
    /// read**: if the id of the content or the size is not `content` and `size`, nothing is written and
    /// the answer is `Changed`; if what is read is not exactly `size` bytes, `Corrupt`. Returns
    /// the bytes written. A failure of `out` is `Io`.
    fn copy_file(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        content: &NodeId,
        size: u64,
        out: &mut dyn Write,
    ) -> Result<u64, RepoError>;

    /// Adds a second key, for the recovery password.
    fn add_key(&mut self, new: &Password) -> Result<(), RepoError>;
}
