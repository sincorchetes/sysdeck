//! A folder of the unit, used **by descriptor**: opened once, and every later step is relative to it
//! (`openat`, `renameat`, `unlinkat`, `fsync`), so no path is resolved a second time and a link or a
//! folder put in the way between two steps cannot make a step land somewhere else.
//!
//! It is the folder of the unit itself (`RuntimeDirectory=` or `StateDirectory=`), and it is refused if
//! it is not the unit's own: another user's, or one that others can write in.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::path::Path;

use rustix::fs::{
    AtFlags, CWD, Dir, FileType, FlockOperation, Mode, OFlags, flock, fstat, openat, renameat,
    unlinkat,
};
use rustix::io::Errno;
use rustix::process::geteuid;

use crate::bound::read_bounded;

/// A name in the folder: a few plain characters and never a path.
const MAX_NAME: usize = 128;

/// Why a step of the folder did not happen. Never a reason to go on as if it had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsError {
    /// The system said no (the number is the `errno`).
    Io(i32),
    /// The folder is not the unit's own: of another user, or writable by others.
    Unsafe,
    /// A name that is not a plain one.
    Name,
    /// The name is there and is not a regular file: a link, a pipe, a folder.
    NotRegular,
    /// A file longer than the bound that was asked.
    TooLarge,
    /// More entries than a folder of the unit can have.
    TooMany,
    /// The name is already there (for a file that must be new).
    Exists,
    /// Another process holds the lock.
    Busy,
}

pub(crate) fn from_errno(errno: Errno) -> FsError {
    match errno {
        Errno::EXIST => FsError::Exists,
        Errno::LOOP | Errno::ISDIR | Errno::NOTDIR | Errno::NXIO => FsError::NotRegular,
        other => FsError::Io(other.raw_os_error()),
    }
}

/// A plain name: letters, digits, `.`, `_` and `-`, not `.` or `..`, and short.
pub(crate) fn plain_name(name: &str) -> Result<(), FsError> {
    let plain = !name.is_empty()
        && name.len() <= MAX_NAME
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    plain.then_some(()).ok_or(FsError::Name)
}

pub struct StateDir {
    pub(crate) fd: OwnedFd,
}

impl StateDir {
    /// Opens the folder without following a link, and checks it is the unit's: of the effective user
    /// and with no write for the group or others.
    pub fn open(path: &Path) -> Result<Self, FsError> {
        let flags = OFlags::RDONLY
            .union(OFlags::DIRECTORY)
            .union(OFlags::NOFOLLOW)
            .union(OFlags::CLOEXEC);
        let fd = openat(CWD, path, flags, Mode::empty()).map_err(from_errno)?;
        let stat = fstat(&fd).map_err(from_errno)?;
        let ours = stat.st_uid == geteuid().as_raw();
        let closed = stat.st_mode & 0o022 == 0;
        if !(ours && closed) {
            return Err(FsError::Unsafe);
        }
        Ok(Self { fd })
    }

    /// A regular file in the folder, opened without following a link and without waiting for a pipe.
    fn open_regular(&self, name: &str, flags: OFlags, mode: u32) -> Result<OwnedFd, FsError> {
        plain_name(name)?;
        let flags = flags
            .union(OFlags::NOFOLLOW)
            .union(OFlags::NONBLOCK)
            .union(OFlags::CLOEXEC);
        let fd = openat(&self.fd, name, flags, Mode::from_raw_mode(mode)).map_err(from_errno)?;
        let kind = FileType::from_raw_mode(fstat(&fd).map_err(from_errno)?.st_mode);
        if kind != FileType::RegularFile {
            return Err(FsError::NotRegular);
        }
        Ok(fd)
    }

    /// The text of a file of at most `max` bytes; `None` if there is no such file.
    pub fn read(&self, name: &str, max: u64) -> Result<Option<String>, FsError> {
        let fd = match self.open_regular(name, OFlags::RDONLY, 0) {
            Ok(fd) => fd,
            Err(FsError::Io(code)) if code == Errno::NOENT.raw_os_error() => return Ok(None),
            Err(other) => return Err(other),
        };
        read_bounded(File::from(fd), max)
            .map(Some)
            .map_err(|_| FsError::TooLarge)
    }

    pub fn remove(&self, name: &str) -> Result<(), FsError> {
        plain_name(name)?;
        unlinkat(&self.fd, name, AtFlags::empty()).map_err(from_errno)
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), FsError> {
        plain_name(from)?;
        plain_name(to)?;
        renameat(&self.fd, from, &self.fd, to).map_err(from_errno)
    }

    /// The names in the folder, at most `most`: more is an error and not a short list. A name that is
    /// not plain text is not listed (it is nobody's of ours).
    pub fn names(&self, most: usize) -> Result<Vec<String>, FsError> {
        let mut names = Vec::new();
        for entry in Dir::read_from(&self.fd).map_err(from_errno)? {
            let entry = entry.map_err(from_errno)?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            if names.len() == most {
                return Err(FsError::TooMany);
            }
            names.push(name.to_owned());
        }
        Ok(names)
    }

    /// Takes the exclusive lock of a file of the folder, making it if it is not there, for as long as
    /// the value lives. The kernel lets it go when the process dies.
    pub fn lock(&self, name: &str) -> Result<Lock, FsError> {
        let fd = self.open_regular(name, OFlags::RDONLY.union(OFlags::CREATE), 0o600)?;
        match flock(&fd, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Lock { _fd: fd }),
            Err(Errno::WOULDBLOCK) => Err(FsError::Busy),
            Err(other) => Err(from_errno(other)),
        }
    }

    /// Whether some process holds the lock of that file: tried by asking for it to read. A file that
    /// is not there is a lock that nobody holds.
    pub fn is_locked(&self, name: &str) -> Result<bool, FsError> {
        let fd = match self.open_regular(name, OFlags::RDONLY, 0) {
            Ok(fd) => fd,
            Err(FsError::Io(code)) if code == Errno::NOENT.raw_os_error() => return Ok(false),
            Err(other) => return Err(other),
        };
        match flock(&fd, FlockOperation::NonBlockingLockShared) {
            Ok(()) => Ok(false),
            Err(Errno::WOULDBLOCK) => Ok(true),
            Err(other) => Err(from_errno(other)),
        }
    }
}

/// A lock of a file of the folder, held while it lives.
pub struct Lock {
    _fd: OwnedFd,
}

#[cfg(test)]
mod tests;
