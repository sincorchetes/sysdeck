//! The one trait the rest of the Backups module is written against.

use crate::{
    error::RepoError,
    id::SnapshotId,
    info::{CheckReport, CheckScope, Listing, SnapshotInfo},
    password::Password,
    path::TreePath,
    retention::{KeepPolicy, Planned, RepoPin, Retention, RetentionPlan},
    spec::BackupSpec,
};

/// An open repository. Making or opening one (a password, a folder) is the constructor of each
/// implementation; everything after is here.
///
/// **There is no restore.** A restore writes untrusted names, modes and owners to a disk and is
/// its own hardened code in its own step (`docs/design/backups.md`, "Restore"); this trait only
/// reads what is in a snapshot, through [`list_dir`](Self::list_dir) and
/// [`read_file_at`](Self::read_file_at).
pub trait Repository {
    /// The pin of this repository as it is now: its id and the device of its folder. The caller
    /// stores it when the repository is made and passes it back to retention.
    fn pin(&self) -> RepoPin;

    /// Reads `spec.root()` and writes a snapshot. A failed backup writes no snapshot.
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

    /// Adds a second key, for the recovery password.
    fn add_key(&mut self, new: &Password) -> Result<(), RepoError>;
}
