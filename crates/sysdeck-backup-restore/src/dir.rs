//! A folder held as an open descriptor, and the only operations that the writer does on a disk. Every
//! one takes **one name** (never a path) relative to the descriptor, and opens with
//! `O_NOFOLLOW`, so that nothing is followed: not a link that was there, not one that was made earlier
//! in the same restore. A name is one component and is checked to be (`single`), which is all that the
//! flags of `openat2` would add: that call is not among the system calls that a unit may keep with
//! `@system-service`, which the machine of `nix/tests/backups-restore.nix` showed by answering `ENOSYS`.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::path::Path;

use rustix::fs::{
    AtFlags, FileType, Mode, OFlags, RenameFlags, Timespec, Timestamps, fchmod, fstatvfs, futimens,
    mkdirat, openat, renameat_with, symlinkat, unlinkat,
};
use rustix::io::Errno;

use crate::{error::RestoreError, room::Room};

/// A folder, open.
pub struct Dir(pub(crate) OwnedFd);

pub(crate) fn io(_: Errno) -> RestoreError {
    RestoreError::Io
}

/// A folder opened to be read: not a link, not a file, and not kept by what is run next. Joined with
/// `union` and not with `|`, which a flag that is not there could not be told from.
fn folder_flags() -> OFlags {
    OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC)
}

/// A file that is made and not opened if it is there: never through a link.
fn file_flags() -> OFlags {
    OFlags::WRONLY
        .union(OFlags::CREATE)
        .union(OFlags::EXCL)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC)
}

/// One name: not empty, not `.` or `..`, no `/` and no NUL.
pub(crate) fn single(name: &str) -> Result<(), RestoreError> {
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0']);
    plain.then_some(()).ok_or(RestoreError::Io)
}

impl Dir {
    /// The folder at `path`, which must be a folder and not a link to one.
    pub fn open(path: &Path) -> Result<Self, RestoreError> {
        let fd = rustix::fs::open(path, folder_flags(), Mode::empty()).map_err(io)?;
        Ok(Self(fd))
    }

    pub fn from_fd(fd: OwnedFd) -> Self {
        Self(fd)
    }

    /// The folder `name` inside this one, which must be a folder and not a link.
    pub fn child(&self, name: &str) -> Result<Self, RestoreError> {
        single(name)?;
        let flags = folder_flags();
        openat(&self.0, name, flags, Mode::empty())
            .map(Self)
            .map_err(io)
    }

    /// Makes the folder `name` (`0700`) and opens it. One that is there already is `Duplicate`.
    pub fn make_dir(&self, name: &str) -> Result<Self, RestoreError> {
        single(name)?;
        match mkdirat(&self.0, name, Mode::from_raw_mode(0o700)) {
            Ok(()) => self.child(name),
            Err(Errno::EXIST) => Err(RestoreError::Duplicate),
            Err(_) => Err(RestoreError::Io),
        }
    }

    /// Makes the file `name` (`0600`) and never opens one that is there: `O_EXCL`, no link followed.
    pub fn create_file(&self, name: &str) -> Result<File, RestoreError> {
        single(name)?;
        let flags = file_flags();
        match openat(&self.0, name, flags, Mode::from_raw_mode(0o600)) {
            Ok(fd) => Ok(File::from(fd)),
            Err(Errno::EXIST) => Err(RestoreError::Duplicate),
            Err(_) => Err(RestoreError::Io),
        }
    }

    /// Makes the link `name` to `target`, as it was written: it is data and is never followed.
    pub fn symlink(&self, target: &str, name: &str) -> Result<(), RestoreError> {
        single(name)?;
        match symlinkat(target, &self.0, name) {
            Ok(()) => Ok(()),
            Err(Errno::EXIST) => Err(RestoreError::Duplicate),
            Err(_) => Err(RestoreError::Io),
        }
    }

    /// Gives `from` the name `to` in this folder, **replacing nothing**.
    pub fn rename_noreplace(&self, from: &str, to: &str) -> Result<(), RestoreError> {
        single(from)?;
        single(to)?;
        match renameat_with(&self.0, from, &self.0, to, RenameFlags::NOREPLACE) {
            Ok(()) => Ok(()),
            Err(Errno::EXIST) => Err(RestoreError::Duplicate),
            Err(_) => Err(RestoreError::Io),
        }
    }

    pub fn unlink(&self, name: &str) -> Result<(), RestoreError> {
        single(name)?;
        unlinkat(&self.0, name, AtFlags::empty()).map_err(io)
    }

    pub fn remove_dir(&self, name: &str) -> Result<(), RestoreError> {
        single(name)?;
        unlinkat(&self.0, name, AtFlags::REMOVEDIR).map_err(io)
    }

    /// The names in this folder and what each is (`.` and `..` left out), never following a link.
    pub fn names(&self) -> Result<Vec<(Vec<u8>, FileType)>, RestoreError> {
        let fd = rustix::io::dup(&self.0).map_err(io)?;
        let mut list = Vec::new();
        for entry in rustix::fs::Dir::read_from(&fd).map_err(io)? {
            let entry = entry.map_err(io)?;
            let name = entry.file_name().to_bytes();
            if name != b"." && name != b".." {
                list.push((name.to_vec(), entry.file_type()));
            }
        }
        Ok(list)
    }

    pub fn is_empty(&self) -> Result<bool, RestoreError> {
        Ok(self.names()?.is_empty())
    }

    /// The room of the file system this folder is on.
    pub fn room(&self) -> Result<Room, RestoreError> {
        let stat = fstatvfs(&self.0).map_err(io)?;
        Ok(Room {
            bytes: stat.f_bavail.saturating_mul(stat.f_frsize),
            inodes: (stat.f_files > 0).then_some(stat.f_favail),
        })
    }

    /// The mode of this folder: the permission bits only.
    pub fn set_mode(&self, mode: u32) -> Result<(), RestoreError> {
        fchmod(&self.0, Mode::from_raw_mode(mode & 0o777)).map_err(io)
    }

    pub fn set_time(&self, seconds: Option<i64>) -> Result<(), RestoreError> {
        set_time(&self.0, seconds)
    }
}

/// The mode of an open file: the permission bits only.
pub fn set_file_mode(file: &File, mode: u32) -> Result<(), RestoreError> {
    fchmod(file, Mode::from_raw_mode(mode & 0o777)).map_err(io)
}

pub fn set_file_time(file: &File, seconds: Option<i64>) -> Result<(), RestoreError> {
    set_time(file, seconds)
}

fn set_time(fd: impl std::os::fd::AsFd, seconds: Option<i64>) -> Result<(), RestoreError> {
    let Some(seconds) = seconds else {
        return Ok(());
    };
    let at = Timespec {
        tv_sec: seconds,
        tv_nsec: 0,
    };
    futimens(
        fd,
        &Timestamps {
            last_access: at,
            last_modification: at,
        },
    )
    .map_err(io)
}
