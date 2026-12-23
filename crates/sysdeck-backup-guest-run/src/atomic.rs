//! A file that is written whole or not at all: its new text is written beside it, made durable, and
//! renamed over it, so that whoever reads it, or comes after a crash, finds the old text complete or
//! the new text complete and never a part.
//!
//! The steps are a trait so that a test can make each of them fail, and see what the others left.

use std::fs::File;
use std::io::Write;

use rustix::fs::{Mode, fsync};

use crate::statedir::{FsError, StateDir, from_errno};

/// The longest name that can be written: the temporary one adds four characters.
const MAX_WRITTEN_NAME: usize = 100;
const NEW: &str = ".new";

/// One call of the system each, relative to the folder.
pub(crate) trait Steps {
    type File;
    /// A file that **must be new**, with exactly this mode, and a link in its place is not followed.
    fn create(&self, name: &str, mode: u32) -> Result<Self::File, FsError>;
    fn write(&self, file: &mut Self::File, bytes: &[u8]) -> Result<(), FsError>;
    fn sync_file(&self, file: &Self::File) -> Result<(), FsError>;
    fn rename(&self, from: &str, to: &str) -> Result<(), FsError>;
    fn sync_dir(&self) -> Result<(), FsError>;
    fn unlink(&self, name: &str) -> Result<(), FsError>;
}

impl Steps for StateDir {
    type File = File;

    fn create(&self, name: &str, mode: u32) -> Result<File, FsError> {
        use rustix::fs::{OFlags, openat};
        crate::statedir::plain_name(name)?;
        let flags = OFlags::WRONLY
            .union(OFlags::CREATE)
            .union(OFlags::EXCL)
            .union(OFlags::NOFOLLOW)
            .union(OFlags::CLOEXEC);
        let fd = openat(&self.fd, name, flags, Mode::from_raw_mode(mode)).map_err(from_errno)?;
        // The mode that was asked for, whatever the mask of the process took away.
        rustix::fs::fchmod(&fd, Mode::from_raw_mode(mode)).map_err(from_errno)?;
        Ok(File::from(fd))
    }

    fn write(&self, file: &mut File, bytes: &[u8]) -> Result<(), FsError> {
        file.write_all(bytes)
            .map_err(|error| FsError::Io(error.raw_os_error().unwrap_or(5)))
    }

    fn sync_file(&self, file: &File) -> Result<(), FsError> {
        fsync(file).map_err(from_errno)
    }

    fn rename(&self, from: &str, to: &str) -> Result<(), FsError> {
        StateDir::rename(self, from, to)
    }

    fn sync_dir(&self) -> Result<(), FsError> {
        fsync(&self.fd).map_err(from_errno)
    }

    fn unlink(&self, name: &str) -> Result<(), FsError> {
        self.remove(name)
    }
}

/// `bytes` as the whole content of `name`. A temporary left by a run that died is removed and made
/// again once; one that cannot be removed (a folder in its place) is an error, and nothing is written.
///
/// If a step fails **before** the rename, the old content is as it was and the temporary is gone. If
/// the last one fails, the new content is in place and the error says it may not be durable.
pub(crate) fn write_atomic_with<S: Steps>(
    steps: &S,
    name: &str,
    bytes: &[u8],
    mode: u32,
) -> Result<(), FsError> {
    if name.len() > MAX_WRITTEN_NAME {
        return Err(FsError::Name);
    }
    let temporary = format!("{name}{NEW}");
    let mut file = match steps.create(&temporary, mode) {
        Err(FsError::Exists) => {
            steps.unlink(&temporary)?;
            steps.create(&temporary, mode)?
        }
        other => other?,
    };
    let staged = steps
        .write(&mut file, bytes)
        .and_then(|()| steps.sync_file(&file))
        .and_then(|()| {
            drop(file);
            steps.rename(&temporary, name)
        });
    if let Err(error) = staged {
        let _ = steps.unlink(&temporary);
        return Err(error);
    }
    steps.sync_dir()
}

impl StateDir {
    /// `bytes` as the whole content of `name`, with this mode (`0o600` or `0o644`).
    pub fn write_atomic(&self, name: &str, bytes: &[u8], mode: u32) -> Result<(), FsError> {
        write_atomic_with(self, name, bytes, mode)
    }
}

#[cfg(test)]
mod tests;
