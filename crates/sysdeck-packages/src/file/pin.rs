//! A package file, pinned: who owns it, where it is, how big it is, when it changed and what it
//! holds. PackageKit reads the path as root some time after the user said yes, so this narrows
//! the window in which the file can be swapped (see `docs/design/toctou-audit.md`, finding 3)
//! but does not close it: only a copy that the user cannot change would.

use std::{
    fs::File,
    io::Read,
    os::fd::OwnedFd,
    path::{Component, Path, PathBuf},
};

use rustix::fs::{FileType, Mode, OFlags, Stat, fstat, open, openat};
use sha2::{Digest, Sha256};

use super::{Problem, me};

/// The biggest file that is hashed.
const MAX_BYTES: u64 = 8 << 30;
const BLOCK: usize = 65_536;
/// Writable by the group or by everyone.
const SHARED_WRITE: u32 = 0o022;
const EVERYONE_WRITE: u32 = 0o002;

/// Which folders on the way to a file are not examined. The default is that every one is, and
/// only the tests, whose folders are in the shared temporary one, say otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trust {
    through: Option<PathBuf>,
    /// The most bytes of a file that are taken.
    most: u64,
}

impl Default for Trust {
    fn default() -> Self {
        Self {
            through: None,
            most: MAX_BYTES,
        }
    }
}

impl Trust {
    /// The folders that are `path` or above it are taken as safe (the tests, which live in the
    /// shared temporary folder).
    #[cfg(test)]
    pub fn through(path: &Path) -> Self {
        Self {
            through: Some(path.to_owned()),
            ..Self::default()
        }
    }

    /// The same, with a lower bound on the size of a file, to be reached by a small one.
    #[cfg(test)]
    fn at_most(self, bytes: u64) -> Self {
        Self {
            most: bytes,
            ..self
        }
    }

    fn skips(&self, folder: &Path) -> bool {
        self.through.as_ref().is_some_and(|t| t.starts_with(folder))
    }
}

/// What a file was when the user was shown it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, u64),
    changed: (i64, u64),
    digest: [u8; 32],
    trust: Trust,
}

impl Pin {
    /// Examines the folders on the way and the file, and hashes it from the very descriptor
    /// that was examined.
    pub fn take(path: &Path, trust: &Trust) -> Result<Self, Problem> {
        Self::take_with(path, trust, || {})
    }

    /// `take`, running `between` once the file is read and before it is looked at again.
    fn take_with(path: &Path, trust: &Trust, between: impl FnOnce()) -> Result<Self, Problem> {
        let (file, before) = open_examined(path, trust)?;
        let digest = hash(file, trust.most)?;
        between();
        // A file that changed while it was read shows when it is looked at again.
        let (_, after) = open_examined(path, trust)?;
        let pin = Self::of(&before, digest, trust);
        if pin.same_file(&after) {
            Ok(pin)
        } else {
            Err(Problem::Changed)
        }
    }

    /// Whether the file at `path` is still what was pinned: the same file, as it was.
    pub fn verify(&self, path: &Path) -> Result<(), Problem> {
        if Self::take(path, &self.trust)? == *self {
            Ok(())
        } else {
            Err(Problem::Changed)
        }
    }

    fn of(stat: &Stat, digest: [u8; 32], trust: &Trust) -> Self {
        Self {
            device: stat.st_dev,
            inode: stat.st_ino,
            size: stat.st_size.cast_unsigned(),
            modified: (stat.st_mtime, stat.st_mtime_nsec),
            changed: (stat.st_ctime, stat.st_ctime_nsec),
            digest,
            trust: trust.clone(),
        }
    }

    fn same_file(&self, stat: &Stat) -> bool {
        *self == Self::of(stat, self.digest, &self.trust)
    }
}

fn owned_and_closed(stat: &Stat, me: u32, writable: u32) -> bool {
    (stat.st_uid == 0 || stat.st_uid == me) && stat.st_mode & writable == 0
}

fn open_directory(from: Option<&OwnedFd>, name: &Path) -> Result<OwnedFd, Problem> {
    let flags = OFlags::DIRECTORY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    let opened = match from {
        Some(dir) => openat(dir, name, flags, Mode::empty()),
        None => open(name, flags, Mode::empty()),
    };
    // A link where a folder should be is what a swap looks like.
    opened.map_err(|_| Problem::Unsafe)
}

/// Opens the file through its folders, one descriptor at a time and never through a link, and
/// refuses it if a folder or the file can be changed by others.
fn open_examined(path: &Path, trust: &Trust) -> Result<(File, Stat), Problem> {
    let me = me().ok_or(Problem::Unsafe)?;
    let mut walked = PathBuf::new();
    let mut dir: Option<OwnedFd> = None;
    let mut parts = path.components().peekable();
    while let Some(part) = parts.next() {
        let name = match part {
            Component::RootDir => Path::new("/"),
            Component::Normal(name) => Path::new(name),
            _ => return Err(Problem::Path),
        };
        walked.push(name);
        if parts.peek().is_none() {
            break;
        }
        let next = open_directory(dir.as_ref(), name)?;
        let stat = fstat(&next).map_err(|_| Problem::Unsafe)?;
        if !trust.skips(&walked) && !owned_and_closed(&stat, me, SHARED_WRITE) {
            return Err(Problem::Unsafe);
        }
        dir = Some(next);
    }
    let name = path.file_name().ok_or(Problem::Path)?;
    let dir = dir.ok_or(Problem::Path)?;
    // No link, and no waiting on a pipe or a device.
    let flags = OFlags::NOFOLLOW
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC);
    let fd = openat(&dir, name, flags, Mode::empty()).map_err(|_| Problem::Missing)?;
    let stat = fstat(&fd).map_err(|_| Problem::Missing)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(Problem::Missing);
    }
    if !owned_and_closed(&stat, me, EVERYONE_WRITE) {
        return Err(Problem::Unsafe);
    }
    if stat.st_size.cast_unsigned() > trust.most {
        return Err(Problem::Kind);
    }
    Ok((File::from(fd), stat))
}

fn hash(mut file: File, most: u64) -> Result<[u8; 32], Problem> {
    let mut hasher = Sha256::new();
    let mut block = vec![0; BLOCK];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut block).map_err(|_| Problem::Missing)?;
        if read == 0 {
            return Ok(hasher.finalize().into());
        }
        total += read as u64;
        if total > most {
            return Err(Problem::Kind);
        }
        hasher.update(&block[..read]);
    }
}

#[cfg(test)]
mod tests;
