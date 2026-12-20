//! The list of datasets that may be backed up, applied by the class that makes snapshots. It is a
//! file of root's; a dataset that is not in it is refused **before** any command is run, whoever
//! sent the request. Only the two calls that name a dataset to read or to make a snapshot of are
//! held to it: what is done to a snapshot afterwards is decided by its own name, marker and guid,
//! so that a dataset taken off the list can still have its snapshots cleaned up.

use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::OFlags;
use sysdeck_backup_snap::{RunnerError, SnapshotName, Source, VolumeList, ZfsName};
use sysdeck_backup_zfs::{Inspection, SnapRef, ZfsRunner};

/// A list is a few lines; this is far more than any.
const MAX_FILE: u64 = 65_536;

/// The datasets of the file. A file that is not there, is too long or has a line that is not a
/// source is an error: the class then serves nothing, which is the safe answer.
pub fn load_datasets(path: &Path) -> Result<Vec<ZfsName>, RunnerError> {
    let mut text = String::new();
    OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
        .map_err(|_| RunnerError::Failed)?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .map_err(|_| RunnerError::Failed)?;
    if text.len() as u64 > MAX_FILE {
        return Err(RunnerError::Failed);
    }
    let list = VolumeList::parse_sources(&text).map_err(|_| RunnerError::Failed)?;
    Ok(list
        .sources()
        .filter_map(|source| match source {
            Source::Zfs(name) => Some(name.clone()),
            Source::Lvm { .. } | Source::Btrfs { .. } => None,
        })
        .collect())
}

pub struct Allowed<R> {
    inner: R,
    datasets: Vec<ZfsName>,
}

impl<R> Allowed<R> {
    pub fn new(inner: R, datasets: Vec<ZfsName>) -> Self {
        Self { inner, datasets }
    }

    fn permits(&self, dataset: &ZfsName) -> Result<(), RunnerError> {
        if self.datasets.contains(dataset) {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }
}

impl<R: ZfsRunner> ZfsRunner for Allowed<R> {
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError> {
        self.permits(dataset)?;
        self.inner.inspect(dataset)
    }

    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError> {
        self.permits(dataset)?;
        self.inner.create(dataset, name)
    }

    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.inner.hold(snap)
    }

    fn mount(&mut self, snap: &SnapRef, at: &std::path::Path) -> Result<(), RunnerError> {
        self.inner.mount(snap, at)
    }

    fn unmount(&mut self, at: &std::path::Path) -> Result<(), RunnerError> {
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
