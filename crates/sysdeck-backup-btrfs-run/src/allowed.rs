//! The list of subvolumes that may be backed up, applied by the class that makes snapshots. It is a file
//! of root's; a subvolume that is not in it is refused **before** any command is run, whoever sent
//! the request. Only the two calls that name a subvolume to read or to make a snapshot of are held
//! to it: what is done to a snapshot afterwards is decided by its name, parent and identity, so that
//! a subvolume taken off the list can still have its snapshots cleaned up.

use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::OFlags;
use sysdeck_backup_btrfs::{BtrfsRunner, Inspection, Mounted, Pin, SnapRef};
use sysdeck_backup_snap::{FsUuid, RunnerError, SnapshotName, Source, SubvolumePath, VolumeList};

/// A list is a few lines; this is far more than any.
const MAX_FILE: u64 = 64 * 1024;

/// The subvolumes of the file, with the file system each is in. A file that is not there, is too long
/// or has a line that is not a source is an error: the class then serves nothing, which is the safe
/// answer.
pub fn load_subvolumes(path: &Path) -> Result<Vec<(FsUuid, SubvolumePath)>, RunnerError> {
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
    let list = VolumeList::parse_all(&text).map_err(|_| RunnerError::Failed)?;
    Ok(list
        .sources()
        .filter_map(|source| match source {
            Source::Btrfs { fs, subvolume } => Some((fs.clone(), subvolume.clone())),
            _ => None,
        })
        .collect())
}

pub struct Allowed<R> {
    inner: R,
    subvolumes: Vec<(FsUuid, SubvolumePath)>,
}

impl<R> Allowed<R> {
    pub fn new(inner: R, subvolumes: Vec<(FsUuid, SubvolumePath)>) -> Self {
        Self { inner, subvolumes }
    }

    fn permits(&self, fs: &FsUuid, subvolume: &SubvolumePath) -> Result<(), RunnerError> {
        if self
            .subvolumes
            .iter()
            .any(|(f, s)| f == fs && s == subvolume)
        {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }
}

impl<R: BtrfsRunner> BtrfsRunner for Allowed<R> {
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError> {
        self.inner.mount_top(fs, at)
    }

    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError> {
        self.permits(fs, subvolume)?;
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
        self.permits(fs, subvolume)?;
        self.inner.create(top, fs, subvolume, source, name)
    }

    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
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
