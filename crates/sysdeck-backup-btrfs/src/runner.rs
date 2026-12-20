//! What a run and the sweep ask of Btrfs, one method for each step. The top level of the file system is
//! mounted by the run at a place of its own (`<run dir>/<run id>-top`) and every other step is told
//! where: the snapshots are made, listed and removed through it, and **only** through it.

use std::path::Path;

use sysdeck_backup_snap::{FsUuid, RunnerError, SnapshotName, SubvolumePath};

use crate::{Pin, SnapRef, SubvolUuid};

/// What a subvolume and its file system are, as one live read shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    pub id: u64,
    pub uuid: SubvolUuid,
    /// The top level is mounted read-write: a snapshot can be made.
    pub writable: bool,
    /// Bytes of the disks that the file system has and cannot find.
    pub missing: u64,
    /// `Free (estimated)`.
    pub free: u64,
    /// What a new chunk of metadata could be made of.
    pub unallocated: u64,
    /// What the chunks of metadata that there are have room for.
    pub metadata_free: u64,
    /// Subvolumes inside it, at any depth: a snapshot has an empty folder where each is.
    pub nested: u32,
    /// Other Btrfs mounted inside the places where it is mounted: the same.
    pub mounted_inside: u32,
}

pub trait BtrfsRunner {
    /// Mounts the top level of the file system at `at`.
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError>;
    /// A live read of the subvolume of the file system whose top level is at `top`; the top level is
    /// read again to be that file system. `Gone` when what is there is not a subvolume.
    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError>;
    /// One read-only snapshot of the subvolume, in our folder, read again afterwards: the `parent` it
    /// has is the `uuid` that was seen, it is read-only and it is where it was made.
    fn create(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        source: &Pin,
        name: &SnapshotName,
    ) -> Result<SnapRef, RunnerError>;
    /// Read-only, where `at` is, after reading the snapshot again through the top level.
    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError>;
    /// A mount of ours, the top level or a snapshot. `Gone` when nothing is mounted there, `Busy` when
    /// it cannot be let go.
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError>;
    /// Only a snapshot that is in our folder, with our name, read-only, with this identity and this
    /// parent. `Gone` when it is not there.
    fn destroy(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError>;
    /// The snapshots of ours that the file system has.
    fn ours(&mut self, top: &Path, fs: &FsUuid) -> Result<Vec<SnapRef>, RunnerError>;
    /// The mounts of runs that are under `run_dir`, of Btrfs, by their names. What is not named as a
    /// run is not looked at.
    fn mounted(&mut self, run_dir: &Path) -> Result<Vec<Mounted>, RunnerError>;
}

/// A mount of a run that is on the machine: the snapshot (`<run id>`) or the top level (`<run id>-top`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mounted {
    pub run: sysdeck_backup_snap::RunId,
    pub top: bool,
    pub at: std::path::PathBuf,
}

impl Inspection {
    /// The identity of the subvolume that was read.
    pub fn pin(&self) -> Pin {
        Pin {
            id: self.id,
            uuid: self.uuid.clone(),
        }
    }
}
