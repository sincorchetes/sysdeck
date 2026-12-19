//! Whose the repository is. The tool of the pin runs as root and makes the repository; the class
//! that writes to it runs as its own user, so the tree that was just made is given to that user.
//! Numbers and not names: nothing here reads a file of accounts.

use std::fs;
use std::os::unix::fs::{MetadataExt, lchown};
use std::path::Path;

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

/// Gives `root` and everything under it to `owner`. Links are changed, never followed.
pub fn give(root: &Path, owner: Owner) -> std::io::Result<()> {
    let mut left = MAX_ENTRIES;
    walk(root, owner, 0, &mut left)
}

fn walk(path: &Path, owner: Owner, depth: usize, left: &mut usize) -> std::io::Result<()> {
    *left = left
        .checked_sub(1)
        .ok_or_else(|| std::io::Error::other("too many entries"))?;
    lchown(path, Some(owner.uid), Some(owner.gid))?;
    let is_dir = fs::symlink_metadata(path)?.file_type().is_dir();
    if is_dir {
        if depth >= MAX_DEPTH {
            return Err(std::io::Error::other("too deep"));
        }
        for entry in fs::read_dir(path)? {
            walk(&entry?.path(), owner, depth + 1, left)?;
        }
    }
    Ok(())
}

/// The owner of a path, as numbers.
pub fn of(path: &Path) -> std::io::Result<Owner> {
    let meta = fs::symlink_metadata(path)?;
    Ok(Owner {
        uid: meta.uid(),
        gid: meta.gid(),
    })
}
