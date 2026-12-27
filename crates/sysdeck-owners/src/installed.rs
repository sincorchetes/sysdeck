//! Whether a program that the probe told is **the installed one** of a given name: for a service
//! that must know that the other end is one program of sysdeck in particular (the keyring, before
//! it believes what its password box says).
//!
//! The probe says where the file of a process is and the SHA-256 of what it holds. That is tied
//! here to a file of root's: the file at that path is opened, must have the name, must belong to
//! `trusted` and be writable by nobody else, in a folder that is the same, and must hold what the
//! probe hashed. A program of the user cannot make such a file, and one that runs something else
//! under that path (a mount of its own, a binary that was replaced) does not have its hash.
//!
//! Every doubt is a no: a path that cannot be opened, a link, a binary that was replaced since it
//! started (the kernel then adds ` (deleted)` to its path, and the name no longer is the name).

use std::{
    fs::{File, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

use rustix::fs::OFlags;

use crate::{
    Program, is_kept,
    programs::{BUDGET, MOST_EXECUTABLE, hash_up_to},
};

/// Why a program is not the installed one. The words are for the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotInstalled {
    /// Its file is not named so (or it was replaced while it ran).
    Name,
    /// The file at its path cannot be opened, or is not a plain file.
    File,
    /// The file or its folder is not of the trusted user, or others can write it.
    Kept,
    /// The file at its path does not hold what the process runs.
    Content,
}

/// Whether `program` is the file named `name` that `trusted` installed.
pub fn is_installed(program: &Program, name: &str, trusted: u32) -> Result<(), NotInstalled> {
    let path = Path::new(&program.exe);
    if path.file_name().and_then(|file| file.to_str()) != Some(name) {
        return Err(NotInstalled::Name);
    }
    let file = open_plain(path).ok_or(NotInstalled::File)?;
    let folder = path
        .parent()
        .and_then(|folder| std::fs::metadata(folder).ok())
        .ok_or(NotInstalled::File)?;
    let meta = file.metadata().map_err(|_| NotInstalled::File)?;
    if !(is_kept(meta.uid(), meta.mode(), trusted) && is_kept(folder.uid(), folder.mode(), trusted))
    {
        return Err(NotInstalled::Kept);
    }
    match hash_up_to(file, MOST_EXECUTABLE, BUDGET) {
        Ok(hash) if hash == program.hash => Ok(()),
        _ => Err(NotInstalled::Content),
    }
}

/// The file at `path`, opened once and never through a link, if it is a plain file.
fn open_plain(path: &Path) -> Option<File> {
    // Not through a link, and not waiting for a pipe that was put in its place.
    let flags = OFlags::NOFOLLOW
        .union(OFlags::NONBLOCK)
        .bits()
        .cast_signed();
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

#[cfg(test)]
#[path = "installed_tests.rs"]
mod tests;
