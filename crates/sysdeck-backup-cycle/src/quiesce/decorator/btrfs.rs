//! `Quiesced` for a Btrfs subvolume: the call that makes the snapshot is `create`, and a snapshot that
//! must not be believed is not mounted, so the cleanup of the run destroys it.

use std::path::Path;

use sysdeck_backup_btrfs::{BtrfsRunner, Inspection, Mounted, Pin, SnapRef};
use sysdeck_backup_snap::{FsUuid, RunnerError, SnapshotName, SubvolumePath};

use super::Quiesced;
use crate::quiesce::Freezer;

impl<R: BtrfsRunner, F: Freezer> BtrfsRunner for Quiesced<R, F> {
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError> {
        self.inner.mount_top(fs, at)
    }

    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError> {
        self.inner.inspect(top, fs, subvolume)
    }

    fn create(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        source: &Pin,
        name: &SnapshotName,
    ) -> Result<SnapRef, RunnerError> {
        self.around(|inner| inner.create(top, fs, subvolume, source, name))
    }

    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        self.unless_spoiled()?;
        self.inner.mount_snapshot(top, snap, at)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.inner.unmount(at)
    }

    fn destroy(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        self.inner.destroy(top, snap)
    }

    fn ours(&mut self, top: &Path, fs: &FsUuid) -> Result<Vec<SnapRef>, RunnerError> {
        self.inner.ours(top, fs)
    }

    fn mounted(&mut self, run_dir: &Path) -> Result<Vec<Mounted>, RunnerError> {
        self.inner.mounted(run_dir)
    }
}

#[cfg(test)]
mod tests;
