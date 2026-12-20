//! Where a snapshot may be mounted: **directly under one folder** that only root may enter, never
//! anywhere else, whatever the request says. Without this the class would mount over any path and
//! unmount any mount on the machine. The folder of each mount is made here, and taken away when the
//! mount is gone.

use std::fs::DirBuilder;
use std::io::ErrorKind;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use sysdeck_backup_snap::{RunnerError, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{Inspection, SnapRef, ZfsRunner};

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

    fn under_root(&self, at: &Path) -> Result<(), RunnerError> {
        if at.parent() == Some(self.root.as_path()) && at.file_name().is_some() {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }
}

impl<R: ZfsRunner> ZfsRunner for Rooted<R> {
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError> {
        self.inner.inspect(dataset)
    }

    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError> {
        self.inner.create(dataset, name)
    }

    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.inner.hold(snap)
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        self.under_root(at)?;
        DirBuilder::new()
            .mode(0o700)
            .create(at)
            .map_err(|_| RunnerError::Busy)?;
        let done = self.inner.mount(snap, at);
        if done.is_err() {
            let _ = std::fs::remove_dir(at);
        }
        done
    }

    /// `Gone` when nothing is mounted there: a folder that can be removed is not a mount point,
    /// and one that is cannot (`EBUSY`), which is how the two are told apart without reading the
    /// table of mounts.
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.under_root(at)?;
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
