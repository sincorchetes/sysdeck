//! Whose the repository is. The tool of the pin runs as root and makes the repository; the class
//! that writes to it runs as its own user, so the tree that was just made is given to that user.
//! Numbers and not names: nothing here reads a file of accounts.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use rustix::fs::FileType;
use sysdeck_backup_restore::{Dir, RestoreError};

/// A folder of a repository that was just made holds a handful of files; a tree this deep or
/// this wide is not that, and is left alone.
const MAX_ENTRIES: usize = 10_000;
const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub uid: u32,
    pub gid: u32,
}

impl Owner {
    /// `<uid>:<gid>`, two numbers.
    pub fn parse(text: &str) -> Option<Self> {
        let (uid, gid) = text.split_once(':')?;
        let number = |s: &str| {
            let plain = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| s.parse().ok()).flatten()
        };
        Some(Self {
            uid: number(uid)?,
            gid: number(gid)?,
        })
    }
}

/// Gives the folder `root` and everything under it to `owner`. Links are changed, never followed.
///
/// Root runs this over a tree that may already belong to somebody else (the tool gives the
/// repository again after writing to it), so no path is walked: each folder is opened from the one
/// that holds it, never through a link, and each entry is given by its name in that open folder.
/// A folder that is swapped for a link while this runs is not entered, and what is given is in
/// the folder that was opened. The folders are given after what is in them, and `root` last.
pub fn give(root: &Path, owner: Owner) -> std::io::Result<()> {
    let name = root.file_name().and_then(|name| name.to_str());
    let (Some(parent), Some(name)) = (root.parent(), name) else {
        return Err(std::io::Error::other("not a folder with a name"));
    };
    let parent = Dir::open(parent).map_err(failed)?;
    // `root` itself is the first entry.
    let mut left = MAX_ENTRIES - 1;
    inside(&parent.child(name).map_err(failed)?, owner, 1, &mut left).map_err(failed)?;
    parent.give(name, owner.uid, owner.gid).map_err(failed)
}

fn inside(dir: &Dir, owner: Owner, depth: usize, left: &mut usize) -> Result<(), RestoreError> {
    for (name, kind) in dir.names()? {
        *left = left.checked_sub(1).ok_or(RestoreError::TooMany)?;
        let name = std::str::from_utf8(&name).map_err(|_| RestoreError::Io)?;
        if kind == FileType::Directory {
            if depth >= MAX_DEPTH {
                return Err(RestoreError::TooDeep);
            }
            let deeper = depth.checked_add(1).ok_or(RestoreError::TooDeep)?;
            inside(&dir.child(name)?, owner, deeper, left)?;
        }
        dir.give(name, owner.uid, owner.gid)?;
    }
    Ok(())
}

fn failed(error: RestoreError) -> std::io::Error {
    std::io::Error::other(format!("{error:?}"))
}

/// The owner of a path, as numbers.
pub fn of(path: &Path) -> std::io::Result<Owner> {
    let meta = fs::symlink_metadata(path)?;
    Ok(Owner {
        uid: meta.uid(),
        gid: meta.gid(),
    })
}
