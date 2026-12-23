//! `Quiesced` for a ZFS dataset: the call that makes the snapshot is `create`, and a snapshot that must
//! not be believed is not held or mounted, so the cleanup of the run destroys it.

use std::path::Path;

use sysdeck_backup_snap::{RunnerError, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{Inspection, SnapRef, ZfsRunner};

use super::Quiesced;
use crate::quiesce::Freezer;

impl<R: ZfsRunner, F: Freezer> ZfsRunner for Quiesced<R, F> {
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError> {
        self.inner.inspect(dataset)
    }

    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError> {
        self.around(|inner| inner.create(dataset, name))
    }

    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.unless_spoiled()?;
        self.inner.hold(snap)
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        self.unless_spoiled()?;
        self.inner.mount(snap, at)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.inner.unmount(at)
    }

    fn release(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.inner.release(snap)
    }

    fn destroy(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.inner.destroy(snap)
    }

    fn ours(&mut self, dataset: &ZfsName) -> Result<Vec<SnapRef>, RunnerError> {
        self.inner.ours(dataset)
    }
}

#[cfg(test)]
mod tests;
