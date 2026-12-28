//! Taking back what a restore left: the temporary names of one that was cut, or all of it.

use rustix::fs::FileType;

use crate::{dir::Dir, error::RestoreError};

/// The beginning of every temporary name (`.sysdeck-restore-<run>-<n>`).
pub(crate) const STAGING: &str = ".sysdeck-restore-";

/// A tree is never deeper than the restore that made it could make; this is only a stop for a
/// folder that somebody else made.
const DEEPEST: usize = 256;

fn text(name: &[u8]) -> Result<&str, RestoreError> {
    std::str::from_utf8(name).map_err(|_| RestoreError::Io)
}

/// Takes **everything** inside `dir` (the folder itself stays), links and files and folders, never
/// following a link and never leaving `dir`. What is not ours to remove is an error and stops it.
pub fn remove_all(dir: &Dir) -> Result<(), RestoreError> {
    remove_inside(dir, 0)
}

fn remove_inside(dir: &Dir, depth: usize) -> Result<(), RestoreError> {
    if depth > DEEPEST {
        return Err(RestoreError::TooDeep);
    }
    for (name, kind) in dir.names()? {
        let name = text(&name)?;
        if kind == FileType::Directory {
            let child = dir.child(name)?;
            remove_inside(&child, deeper(depth)?)?;
            dir.remove_dir(name)?;
        } else {
            dir.unlink(name)?;
        }
    }
    Ok(())
}

/// Takes the temporary files of a restore that was cut, wherever they are under `dir`, and **nothing
/// else**: only a regular file whose name begins with [`STAGING`]. How many it took.
pub fn sweep(dir: &Dir) -> Result<u64, RestoreError> {
    sweep_inside(dir, 0)
}

fn sweep_inside(dir: &Dir, depth: usize) -> Result<u64, RestoreError> {
    if depth > DEEPEST {
        return Err(RestoreError::TooDeep);
    }
    let mut taken = 0u64;
    for (name, kind) in dir.names()? {
        let Ok(name) = std::str::from_utf8(&name) else {
            continue;
        };
        match kind {
            FileType::Directory => {
                let below = sweep_inside(&dir.child(name)?, deeper(depth)?)?;
                taken = taken.saturating_add(below);
            }
            FileType::RegularFile if name.starts_with(STAGING) => {
                dir.unlink(name)?;
                taken = taken.saturating_add(1);
            }
            _ => {}
        }
    }
    Ok(taken)
}

/// One level further down.
fn deeper(depth: usize) -> Result<usize, RestoreError> {
    depth.checked_add(1).ok_or(RestoreError::TooDeep)
}
