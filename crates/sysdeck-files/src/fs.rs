//! Reading the disk, behind a trait so that the panel does not depend on the real one.
//!
//! This is the **documented exception** to the rule that everything goes through D-Bus and
//! systemd: files have no such API. It is read-only (nothing is created, changed or
//! deleted), runs unprivileged as the user of the TUI, spawns no process and has no
//! `unsafe` of ours. Everything it reads comes from whoever made the files, so counts,
//! sizes and lengths are bounded before anything is allocated.

use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::Path,
    time::SystemTime,
};

use crate::{
    model::{Entry, Kind, Listing, MAX_ENTRIES, Preview, Target, clean},
    preview::{self, MAX_BYTES},
};

pub trait Filesystem: Send + Sync + 'static {
    /// The entries of a folder, in no particular order.
    fn list(&self, folder: &Path) -> io::Result<Listing>;

    /// What to show for something of this `kind` at `path`.
    fn preview(&self, path: &Path, kind: Kind) -> io::Result<Preview>;
}

/// The disk of this machine.
pub struct Disk {
    limit: usize,
}

impl Default for Disk {
    fn default() -> Self {
        Self { limit: MAX_ENTRIES }
    }
}

impl Disk {
    /// A disk that lists no more than `limit` entries of a folder.
    #[cfg(test)]
    pub fn limited(limit: usize) -> Self {
        Self { limit }
    }
}

/// What kind of entry a file type is. A link is followed once, to say where it leads.
fn kind_of(file_type: fs::FileType, path: &Path) -> Kind {
    if file_type.is_dir() {
        Kind::Dir
    } else if file_type.is_file() {
        Kind::File
    } else if file_type.is_symlink() {
        match fs::metadata(path) {
            Ok(target) if target.is_dir() => Kind::Symlink(Target::Dir),
            Ok(target) if target.is_file() => Kind::Symlink(Target::File),
            Ok(_) => Kind::Other,
            Err(_) => Kind::Symlink(Target::Broken),
        }
    } else {
        Kind::Other
    }
}

/// How long ago `modified` was, when it was not in the future.
fn age(modified: io::Result<SystemTime>) -> Option<std::time::Duration> {
    SystemTime::now().duration_since(modified.ok()?).ok()
}

impl Filesystem for Disk {
    fn list(&self, folder: &Path) -> io::Result<Listing> {
        let mut entries = Vec::new();
        let mut truncated = false;
        for found in fs::read_dir(folder)? {
            // An entry can vanish between the list and the reading of it.
            let Ok(found) = found else { continue };
            let Ok(metadata) = found.metadata() else {
                continue;
            };
            if entries.len() == self.limit {
                truncated = true;
                break;
            }
            let path = found.path();
            let kind = kind_of(metadata.file_type(), &path);
            entries.push(Entry {
                name: clean(&found.file_name().to_string_lossy()),
                kind,
                size: if kind == Kind::File {
                    metadata.len()
                } else {
                    0
                },
                age: age(metadata.modified()),
                mode: metadata.permissions().mode() & 0o7777,
            });
        }
        Ok(Listing { entries, truncated })
    }

    fn preview(&self, path: &Path, kind: Kind) -> io::Result<Preview> {
        match kind {
            Kind::Dir | Kind::Symlink(Target::Dir) => self.list(path).map(Preview::Folder),
            Kind::Symlink(Target::Broken) => Ok(Preview::Broken),
            Kind::Other => Ok(Preview::Special),
            Kind::File | Kind::Symlink(Target::File) => read_file(path),
        }
    }
}

/// The start of a file. Only a regular file is opened: opening a pipe or a device can wait
/// for ever. A link is followed to what it leads to.
fn read_file(path: &Path) -> io::Result<Preview> {
    let size = fs::metadata(path)?;
    if !size.is_file() {
        return Ok(Preview::Special);
    }
    let mut head = Vec::new();
    File::open(path)?
        .take(MAX_BYTES as u64)
        .read_to_end(&mut head)?;
    let has_more = size.len() > head.len() as u64;
    Ok(match preview::text(&head, has_more) {
        Some((lines, more)) => Preview::Text { lines, more },
        None => Preview::Binary(size.len()),
    })
}

#[cfg(test)]
mod tests;
