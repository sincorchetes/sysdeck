//! Where a run may mount: **directly under one folder** that only root may enter, and with the name of a
//! run (`<run id>` for a snapshot, `<run id>-top` for the top level of a file system), never anywhere
//! else, whatever the request says. Without this the class would mount over any path and unmount any
//! mount of the machine, and would make snapshots through any folder. The folder of each mount is made
//! here (`0700`) and taken away when the mount is gone.

use std::fs::DirBuilder;
use std::io::ErrorKind;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use sysdeck_backup_btrfs::{BtrfsRunner, Inspection, Mounted, Pin, SnapRef};
use sysdeck_backup_snap::{FsUuid, RunId, RunnerError, SnapshotName, SubvolumePath};

pub struct Rooted<R> {
    inner: R,
    root: PathBuf,
}

impl<R> Rooted<R> {
    pub fn new(inner: R, root: &Path) -> Self {
        Self {
            inner,
            root: root.to_path_buf(),
        }
    }

    /// `<root>/<run id>-top`.
    fn is_top(&self, at: &Path) -> bool {
        self.name_of(at)
            .and_then(|name| name.strip_suffix("-top"))
            .is_some_and(|id| RunId::parse(id).is_ok())
    }

    /// `<root>/<run id>`.
    fn is_snapshot_place(&self, at: &Path) -> bool {
        self.name_of(at)
            .is_some_and(|name| RunId::parse(name).is_ok())
    }

    fn name_of<'a>(&self, at: &'a Path) -> Option<&'a str> {
        if at.parent() == Some(self.root.as_path()) {
            at.file_name().and_then(|n| n.to_str())
        } else {
            None
        }
    }

    fn top(&self, at: &Path) -> Result<(), RunnerError> {
        if self.is_top(at) {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }

    /// A folder for a mount, where nothing is.
    fn make(at: &Path) -> Result<(), RunnerError> {
        DirBuilder::new()
            .mode(0o700)
            .create(at)
            .map_err(|_| RunnerError::Busy)
    }
}

impl<R: BtrfsRunner> BtrfsRunner for Rooted<R> {
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError> {
        self.top(at)?;
        Self::make(at)?;
        let done = self.inner.mount_top(fs, at);
        if done.is_err() {
            let _ = std::fs::remove_dir(at);
        }
        done
    }

    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError> {
        self.top(top)?;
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
        self.top(top)?;
        self.inner.create(top, fs, subvolume, source, name)
    }

    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        self.top(top)?;
        if !self.is_snapshot_place(at) {
            return Err(RunnerError::Failed);
        }
        Self::make(at)?;
        let done = self.inner.mount_snapshot(top, snap, at);
        if done.is_err() {
            let _ = std::fs::remove_dir(at);
        }
        done
    }

    /// `Gone` when nothing is mounted there: a folder that can be removed is not a mount point, and
    /// one that is cannot (`EBUSY`), which is how the two are told apart without reading the table.
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        if !(self.is_top(at) || self.is_snapshot_place(at)) {
            return Err(RunnerError::Failed);
        }
        match self.inner.unmount(at) {
            Ok(()) => {
                let _ = std::fs::remove_dir(at);
                Ok(())
            }
            Err(error) => match std::fs::remove_dir(at) {
                Ok(()) => Err(RunnerError::Gone),
                Err(gone) if gone.kind() == ErrorKind::NotFound => Err(RunnerError::Gone),
                Err(_) => Err(match error {
                    RunnerError::TimedOut => RunnerError::TimedOut,
                    _ => RunnerError::Busy,
                }),
            },
        }
    }

    fn destroy(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        self.top(top)?;
        self.inner.destroy(top, snap)
    }

    fn ours(&mut self, top: &Path, fs: &FsUuid) -> Result<Vec<SnapRef>, RunnerError> {
        self.top(top)?;
        self.inner.ours(top, fs)
    }

    fn mounted(&mut self, run_dir: &Path) -> Result<Vec<Mounted>, RunnerError> {
        if run_dir != self.root {
            return Err(RunnerError::Failed);
        }
        self.inner.mounted(run_dir)
    }
}
