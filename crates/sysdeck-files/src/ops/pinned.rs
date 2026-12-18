//! What the user confirmed, pinned, and acting on it through a descriptor of its folder.
//!
//! A delete is confirmed some time after the listing it was chosen from, and the name in that
//! listing can by then be another file (a download, a build, a swap). So each entry is pinned
//! (device, inode, modification time and kind) when the listing is made, and acting on it
//! finds it again **relative to the descriptor of its folder**, opened without following a
//! link, and compares: a difference is a refusal and nothing is touched. See
//! `docs/design/toctou-audit.md`, finding 8.

use std::{fs::Metadata, io, os::fd::OwnedFd, os::unix::fs::MetadataExt, path::Path};

use rustix::{
    fs::{AtFlags, Dir, FileType, Mode, OFlags, Stat, fstat, open, openat, statat, unlinkat},
    io::Errno,
};

/// How deep a tree is followed down before it is refused.
const MAX_DEPTH: usize = 256;

/// What an entry was when it was listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    device: u64,
    inode: u64,
    modified: (i64, i64),
    kind: u32,
}

impl Pin {
    /// Of what was read without following a link.
    pub fn of(metadata: &Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            kind: metadata.mode() & TYPE_BITS,
        }
    }

    fn of_stat(stat: &Stat) -> Self {
        Self {
            device: stat.st_dev,
            inode: stat.st_ino,
            modified: (stat.st_mtime, stat.st_mtime_nsec.cast_signed()),
            kind: stat.st_mode & TYPE_BITS,
        }
    }

    /// A pin that matches nothing real, for the panels' tests that never touch a disk.
    #[cfg(test)]
    pub fn unknown() -> Self {
        Self {
            device: 0,
            inode: 0,
            modified: (0, 0),
            kind: 0,
        }
    }

    fn is_dir(&self) -> bool {
        FileType::from_raw_mode(self.kind) == FileType::Directory
    }
}

/// `S_IFMT`: the bits of a mode that say what the file is.
const TYPE_BITS: u32 = 0o170_000;

/// A name of a folder and what it was when the user chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    pub name: String,
    pub pin: Option<Pin>,
}

/// A folder, held by a descriptor that was not reached through a link.
pub(super) struct Anchor(OwnedFd);

fn changed() -> io::Error {
    io::Error::new(
        io::ErrorKind::ResourceBusy,
        "it changed since you chose it: nothing was touched",
    )
}

fn directory_flags() -> OFlags {
    OFlags::DIRECTORY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC)
}

impl Anchor {
    pub(super) fn open(folder: &Path) -> io::Result<Self> {
        Ok(Self(open(folder, directory_flags(), Mode::empty())?))
    }

    /// The entry, found again by its name in the folder, if it is the one that was pinned.
    pub(super) fn check(&self, name: &str, pin: Option<Pin>) -> io::Result<Pin> {
        let wanted = pin.ok_or_else(changed)?;
        let found = statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if Pin::of_stat(&found) == wanted {
            Ok(wanted)
        } else {
            Err(changed())
        }
    }

    /// Takes the entry away if it is the pinned one: a link is deleted and never what it leads
    /// to. A folder is opened and compared **through its own descriptor**, so what is emptied
    /// is the one that was pinned, and only then is it removed by name, which only works if it
    /// is empty.
    pub(super) fn remove(&self, name: &str, pin: Option<Pin>) -> io::Result<()> {
        let wanted = self.check(name, pin)?;
        if !wanted.is_dir() {
            return Ok(unlinkat(&self.0, name, AtFlags::empty())?);
        }
        let inside = openat(&self.0, name, directory_flags(), Mode::empty())?;
        if Pin::of_stat(&fstat(&inside)?) != wanted {
            return Err(changed());
        }
        empty(&inside, 0)?;
        Ok(unlinkat(&self.0, name, AtFlags::REMOVEDIR)?)
    }
}

/// Takes everything out of the folder `fd`, the folders below it included.
fn empty(fd: &OwnedFd, depth: usize) -> io::Result<()> {
    if depth >= MAX_DEPTH {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "too deep"));
    }
    for entry in Dir::read_from(fd)? {
        let entry = entry?;
        let name = entry.file_name();
        if matches!(name.to_bytes(), b"." | b"..") {
            continue;
        }
        if is_folder(fd, &entry)? {
            let below = openat(fd, name, directory_flags(), Mode::empty())?;
            empty(&below, depth + 1)?;
            unlinkat(fd, name, AtFlags::REMOVEDIR)?;
        } else {
            unlinkat(fd, name, AtFlags::empty())?;
        }
    }
    Ok(())
}

fn is_folder(fd: &OwnedFd, entry: &rustix::fs::DirEntry) -> Result<bool, Errno> {
    folder_by(entry.file_type(), || {
        let found = statat(fd, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(FileType::from_raw_mode(found.st_mode))
    })
}

/// What the listing says it is; and only when it does not say (some file systems), the entry is
/// looked at, without following a link.
fn folder_by(
    listed: FileType,
    looked_at: impl FnOnce() -> Result<FileType, Errno>,
) -> Result<bool, Errno> {
    let kind = match listed {
        FileType::Unknown => looked_at()?,
        known => known,
    };
    Ok(kind == FileType::Directory)
}

#[cfg(test)]
mod tests;
