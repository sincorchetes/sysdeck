//! The walk: from the home, which names there are, as an [`Index`]. It uses a stack of its own and not
//! the call stack, so that a tree as deep as a path may be does not overflow it, and it holds no more
//! than the bound of the index.
//!
//! **What is `skipped`** (`docs/design/finder.md`): what the walk meant to take and could not. A directory
//! that cannot be read, or whose file system cannot be asked about; a name that the file system could
//! not give; a name that is not text; a path that is too long. What is left out on purpose is **not**
//! counted: the places of [`crate::is_excluded`], a link (it is listed as `Other` and not followed),
//! and a directory on another file system (it is listed and not entered).

use std::path::Path;

use crate::error::Error;
use crate::exclusions::is_excluded;
use crate::format::MAX_ENTRIES;
use crate::fs::Filesystem;
use crate::model::{Entry, Index, Kind};
use crate::paths::is_valid_path;

/// What bounds a pass. The index has its own bound; this one is there to try the edge with a few.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
        }
    }
}

/// The index of everything under `home`, made at `now` (seconds since 1970). `home` is the real
/// path: a link in the name is not followed here, as none below it is.
pub fn scan(fs: &impl Filesystem, home: &Path, now: u64) -> Result<Index, Error> {
    scan_with(fs, home, now, Limits::default())
}

pub fn scan_with(
    fs: &impl Filesystem,
    home: &Path,
    now: u64,
    limits: Limits,
) -> Result<Index, Error> {
    let home_device = fs.device(home)?;
    let mut entries: Vec<Entry> = Vec::new();
    let mut skipped: usize = 0;
    let mut partial = false;
    // The directories still to be read, as paths from the home; the home is the empty one.
    let mut pending = vec![String::new()];
    'walk: while let Some(directory) = pending.pop() {
        if entries.len() >= limits.max_entries {
            partial = true;
            break;
        }
        let path = home.join(&directory);
        let room = limits.max_entries - entries.len();
        let mut listing = match fs.entries(&path, room) {
            Ok(listing) => listing,
            // The home that cannot be read is no index at all, and not an empty one.
            Err(error) if directory.is_empty() => return Err(error.into()),
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        skipped += listing.unreadable;
        partial |= listing.cut;
        // A fixed order, so that two passes over the same tree make the same index.
        listing.found.sort_by(|a, b| a.name.cmp(&b.name));
        let beside_a_manifest = listing
            .found
            .iter()
            .any(|found| found.kind == Kind::File && found.name == "Cargo.toml");
        let mut subdirectories = Vec::new();
        for found in listing.found {
            let Some(name) = found.name.to_str() else {
                skipped += 1;
                continue;
            };
            let relative = join(&directory, name);
            if !is_valid_path(&relative) {
                skipped += 1;
                continue;
            }
            if found.kind == Kind::Directory && is_excluded(&relative, beside_a_manifest) {
                continue;
            }
            if entries.len() == limits.max_entries {
                partial = true;
                break 'walk;
            }
            entries.push(Entry {
                kind: found.kind,
                path: relative.clone(),
            });
            if found.kind == Kind::Directory {
                subdirectories.push(relative);
            }
        }
        // Read next in order of name: the stack gives back the last one first.
        for relative in subdirectories.into_iter().rev() {
            match fs.device(&home.join(&relative)) {
                Ok(device) if device == home_device => pending.push(relative),
                // Another file system: listed, and not entered.
                Ok(_) => {}
                Err(_) => skipped += 1,
            }
        }
    }
    Ok(Index {
        scanned_at: now,
        partial,
        skipped: u32::try_from(skipped).unwrap_or(u32::MAX),
        entries,
    })
}

fn join(directory: &str, name: &str) -> String {
    if directory.is_empty() {
        name.to_owned()
    } else {
        format!("{directory}/{name}")
    }
}

#[cfg(test)]
mod bounds_tests;
#[cfg(test)]
mod tests;
