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

use rustix::{
    fs::{FileType, Mode, OFlags, Stat, fgetxattr, fstat, open, openat},
    io::Errno,
};
use sha2::{Digest, Sha256};
use sysdeck_core::group_file::private::{MAX_BYTES as MAX_ACCOUNT_BYTES, is_private_group_of};

use super::{Problem, me};

/// The biggest file that is hashed.
const MAX_BYTES: u64 = 8 << 30;
const BLOCK: usize = 65_536;
const GROUP_WRITE: u32 = 0o020;
const EVERYONE_WRITE: u32 = 0o002;
/// The extended attribute that holds the POSIX access list of a file.
const ACCESS_LIST: &str = "system.posix_acl_access";

/// Which folders on the way to a file are not examined, and where the accounts are read from to
/// tell a private group from a shared one. The default is that every folder is examined and that
/// the accounts are the system's; only the tests, whose folders are in the shared temporary one,
/// say otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trust {
    through: Option<PathBuf>,
    /// The most bytes of a file that are taken.
    most: u64,
    passwd: PathBuf,
    group: PathBuf,
}

impl Default for Trust {
    fn default() -> Self {
        Self {
            through: None,
            most: MAX_BYTES,
            passwd: PathBuf::from("/etc/passwd"),
            group: PathBuf::from("/etc/group"),
        }
    }
}

impl Trust {
    /// The folders that are `path` or above it are taken as safe (the tests, which live in the
    /// shared temporary folder). No group is private here until the test says where the accounts
    /// are (`with_accounts`), so what the tests say never depends on the machine they run on.
    #[cfg(test)]
    pub fn through(path: &Path) -> Self {
        Self {
            through: Some(path.to_owned()),
            passwd: PathBuf::new(),
            group: PathBuf::new(),
            ..Self::default()
        }
    }

    /// The same, reading the accounts from these two files.
    #[cfg(test)]
    pub fn with_accounts(self, passwd: &Path, group: &Path) -> Self {
        Self {
            passwd: passwd.to_owned(),
            group: group.to_owned(),
            ..self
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

    /// Whether `gid` is the private group of the user `owner`: their main group, with nobody else
    /// in it. Only then is a folder that the group can write as closed as one it cannot. A file
    /// that cannot be read, or is too big, or is not what it should be, says no.
    fn is_private_group(&self, owner: u32, gid: u32) -> bool {
        let (Some(passwd), Some(group)) = (read_bounded(&self.passwd), read_bounded(&self.group))
        else {
            return false;
        };
        is_private_group_of(&passwd, &group, owner, gid)
    }

    /// Whether only the user and root can write a folder or the file: it is theirs, and nobody
    /// can write it but the owner and a group that is the owner's alone, with no access list
    /// that names anyone else.
    fn is_closed(&self, opened: &OwnedFd, stat: &Stat, me: u32) -> bool {
        let theirs = stat.st_uid == 0 || stat.st_uid == me;
        let group_ok = stat.st_mode & GROUP_WRITE == 0
            || (!has_access_list(opened) && self.is_private_group(stat.st_uid, stat.st_gid));
        theirs && stat.st_mode & EVERYONE_WRITE == 0 && group_ok
    }
}

/// A file of the system, read up to the bound that is kept for it; `None` if it cannot be read or
/// is bigger.
fn read_bounded(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_ACCOUNT_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= MAX_ACCOUNT_BYTES).then_some(text)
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

/// Whether the access list of `opened` has entries beyond the owner, the group and the others.
/// With them the group bits of the mode are the mask of the list, so they no longer say that
/// only the group can write; a list that cannot be read says yes.
fn has_access_list(opened: &OwnedFd) -> bool {
    // An empty buffer asks only for the size, which is enough to know the list is there.
    let mut nothing: [u8; 0] = [];
    match fgetxattr(opened, ACCESS_LIST, &mut nothing) {
        Ok(_) => true,
        Err(error) => error != Errno::NODATA && error != Errno::NOTSUP,
    }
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
/// refuses it if a folder or the file can be changed by others: one rule for both, so a package
/// that a shared group can write is refused as its folder would be.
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
        if !trust.skips(&walked) && !trust.is_closed(&next, &stat, me) {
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
    if !trust.is_closed(&fd, &stat, me) {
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
mod private_tests;
#[cfg(test)]
mod tests;
