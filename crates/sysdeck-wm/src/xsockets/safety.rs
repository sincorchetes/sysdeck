//! What is checked of the files a display keeps in `/tmp`, a folder that anybody writes in: the
//! folder of the sockets must be the one X programs expect (a folder of root's or of the user,
//! not a link, and sticky if anybody can write in it), or an X program could be made to talk to a
//! socket that somebody else put there; and a lock is only the user's own to read and to take
//! over.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Anybody that is not the owner can write.
const OTHERS_WRITE: u32 = 0o022;
/// The sticky bit: only the owner of a file may remove it.
const STICKY: u32 = 0o1000;
/// The mode that `/tmp/.X11-unix` is made with, as `tmpfiles` makes it.
pub const SHARED: u32 = 0o1777;
/// A lock holds the number of a process: it is never long.
const LOCK_LONGEST: u64 = 64;

/// Why a folder is not one to put the sockets in, if it is not.
pub fn directory_problem(
    is_link: bool,
    is_folder: bool,
    owner: u32,
    mode: u32,
    me: u32,
) -> Option<&'static str> {
    if is_link {
        Some("is a link")
    } else if !is_folder {
        Some("is not a folder")
    } else if owner != 0 && owner != me {
        Some("belongs to another user")
    } else if mode & OTHERS_WRITE != 0 && mode & STICKY == 0 {
        Some("can be written by anybody and is not sticky")
    } else {
        None
    }
}

/// Fails if what is at `path` is not a folder to put the sockets in. It looks at the link itself.
pub fn check_directory(path: &Path, me: u32) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    match directory_problem(
        meta.file_type().is_symlink(),
        meta.is_dir(),
        meta.uid(),
        meta.mode(),
        me,
    ) {
        Some(why) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} {why}", path.display()),
        )),
        None => Ok(()),
    }
}

/// The folder as X programs expect it: made if it is not there (as `tmpfiles` makes it), and then
/// looked at, so that what was found, or put there meanwhile, is what is used.
pub fn ensure_directory(path: &Path, me: u32) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(path)?;
            fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(SHARED))?;
        }
        Err(error) => return Err(error),
    }
    check_directory(path, me)
}

/// What a lock file says.
#[derive(Debug, PartialEq, Eq)]
pub enum Lock {
    Missing,
    /// Made by the user, with the number of a process.
    Held(u32),
    /// There is something, and it is not a lock of the user's: a link, a file of somebody else.
    Foreign,
    /// The user's own, and it does not hold a number.
    Garbled,
}

pub fn read_lock(path: &Path, me: u32) -> Lock {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Lock::Missing;
    };
    if !meta.file_type().is_file() || meta.uid() != me {
        return Lock::Foreign;
    }
    // What is opened is what was looked at: a file put there between the two is not read.
    let Ok(file) = File::open(path) else {
        return Lock::Foreign;
    };
    match file.metadata() {
        Ok(opened) if is_same_file(&opened, &meta) => {}
        _ => return Lock::Foreign,
    }
    let mut text = String::new();
    if file.take(LOCK_LONGEST).read_to_string(&mut text).is_err() {
        return Lock::Garbled;
    }
    text.trim().parse().map_or(Lock::Garbled, Lock::Held)
}

/// Whether both are the same file: the same device and the same inode.
fn is_same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    a.ino() == b.ino() && a.dev() == b.dev()
}

#[cfg(test)]
mod tests;
