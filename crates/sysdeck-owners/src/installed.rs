//! Whether a program that the probe told runs **the file that is at its path**, under a given
//! name: the half of "it is the installed one" that a service can see for itself (the keyring,
//! before it believes what its password box says).
//!
//! The probe says where the file of a process is and the SHA-256 of what it holds. That is tied
//! here to the file at that path as this service sees it: it is opened, must have the name and
//! must hold what the probe hashed. A program that runs something else under that path (a mount
//! of its own, a binary that was replaced) does not have its hash.
//!
//! **Whose the file is, is not looked at here**: it is asked of the probe (`Probe::identify`, the
//! rule of `of_process`: the file that runs and its folder are root's and nobody else can write
//! them). A service that lives in a user namespace of its own, as the keyring does, has the user
//! as its only id: root is nobody there, and no file is seen to be root's.
//!
//! Every doubt is a no: a path that cannot be opened, a link, a binary that was replaced since it
//! started (the kernel then adds ` (deleted)` to its path, and the name no longer is the name).

use std::{
    fs::{File, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

use rustix::fs::OFlags;

use crate::{
    Program,
    programs::{BUDGET, MOST_EXECUTABLE, hash_up_to},
};

/// Why a program does not run the file at its path. The words are for the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAtItsPath {
    /// Its file is not named so (or it was replaced while it ran).
    Name,
    /// The file at its path cannot be opened, or is not a plain file.
    File,
    /// The file at its path does not hold what the process runs.
    Content,
}

/// Whether `program` runs the file named `name` that is at its path.
pub fn runs_the_file_at_its_path(program: &Program, name: &str) -> Result<(), NotAtItsPath> {
    let path = Path::new(&program.exe);
    if path.file_name().and_then(|file| file.to_str()) != Some(name) {
        return Err(NotAtItsPath::Name);
    }
    let file = open_plain(path).ok_or(NotAtItsPath::File)?;
    match hash_up_to(file, MOST_EXECUTABLE, BUDGET) {
        Ok(hash) if hash == program.hash => Ok(()),
        _ => Err(NotAtItsPath::Content),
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
