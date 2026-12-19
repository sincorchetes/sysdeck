//! The lock of a run: the answer to "is this run alive" that the sweep needs. The driver of a run
//! takes it **before anything else** (before the journal, before the first `lvcreate`) and holds
//! it until the run ends. The kernel lets go of a `flock` when the process dies, so a run that was
//! killed reads as not alive, and nothing a run made is swept while it lives.

use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use sysdeck_backup_snap::{Liveness, RunId, RunnerError};

use crate::files;

const SUFFIX: &str = "lock";

pub struct RunLock {
    // Held for as long as the value lives.
    _file: File,
    path: PathBuf,
}

impl RunLock {
    /// `Busy` if another process holds a run with this id: ids are never reused.
    pub fn take(dir: &Path, run: RunId) -> Result<Self, RunnerError> {
        let path = files::run_file(dir, run, SUFFIX);
        let file = files::open(&path, true).map_err(|_| RunnerError::Failed)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file, path }),
            Err(TryLockError::WouldBlock) => Err(RunnerError::Busy),
            Err(TryLockError::Error(_)) => Err(RunnerError::Failed),
        }
    }

    /// The run ended: the file goes while the lock is still held, so that nothing else can have
    /// taken it, and the lock goes with the value.
    pub fn release(self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The question, answered by trying to take the lock for reading: it fails only while the run
/// holds it. A missing file means no such run is alive.
pub struct FlockLiveness {
    dir: PathBuf,
}

impl FlockLiveness {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }
}

impl Liveness for FlockLiveness {
    fn holds(&mut self, run: RunId) -> Result<bool, RunnerError> {
        let path = files::run_file(&self.dir, run, SUFFIX);
        let file = match files::open(&path, false) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            Err(_) => return Err(RunnerError::Failed),
        };
        match file.try_lock_shared() {
            // Nobody holds it: the run is dead, and its file is of no use to anyone. The id of a run
            // is never used again and the run takes its lock before it makes anything, so a run
            // that is not alive and has left something is not about to start.
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
                Ok(false)
            }
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(_)) => Err(RunnerError::Failed),
        }
    }
}
