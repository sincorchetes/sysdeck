//! Reading the disk, behind a trait so that the panel does not depend on the real one.
//!
//! This is the **documented exception** to the rule that everything goes through D-Bus and
//! systemd: files have no such API. It runs unprivileged as the user of the TUI, spawns no
//! process and has no `unsafe` of ours. Everything it reads comes from whoever made the
//! files, so counts, sizes and lengths are bounded before anything is allocated. What can be
//! done to the files is in [`crate::ops`].

use std::{
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::SystemTime,
};

use rustix::fs::OFlags;

use crate::{
    model::{Entry, Kind, Listing, MAX_ENTRIES, Preview, Target, clean},
    ops::{self, Operation, Pin, Places, Report},
    preview::{self, MAX_BYTES},
};

pub trait Filesystem: Send + Sync + 'static {
    /// The entries of a folder, in no particular order.
    fn list(&self, folder: &Path) -> io::Result<Listing>;

    /// What to show for something of this `kind` at `path`.
    fn preview(&self, path: &Path, kind: Kind) -> io::Result<Preview>;

    /// The folder where the trash keeps what it holds, if there is one.
    fn trash_folder(&self) -> Option<PathBuf>;

    /// Does `operation` to the files, and says how it went.
    fn operate(&self, operation: &Operation) -> Result<Report, String>;
}

/// The disk of this machine.
pub struct Disk {
    limit: usize,
    places: Places,
}

impl Default for Disk {
    fn default() -> Self {
        Self {
            limit: MAX_ENTRIES,
            places: Places::of_user(),
        }
    }
}

impl Disk {
    /// A disk whose trash and home folder are `places`.
    #[cfg(test)]
    pub fn in_places(places: Places) -> Self {
        Self {
            limit: MAX_ENTRIES,
            places,
        }
    }

    /// A disk that lists no more than `limit` entries of a folder.
    #[cfg(test)]
    pub fn limited(limit: usize) -> Self {
        Self {
            limit,
            places: Places::of_user(),
        }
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
        // A trash that has never been used has no folder yet: it is empty.
        let in_trash = folder == self.places.files();
        let found = match fs::read_dir(folder) {
            Err(error) if in_trash && error.kind() == io::ErrorKind::NotFound => {
                return Ok(Listing { entries, truncated });
            }
            read => read?,
        };
        for found in found {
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
            let raw = found.file_name();
            let name = clean(&raw.to_string_lossy());
            let exact = raw.to_str() == Some(name.as_str());
            let kind = kind_of(metadata.file_type(), &path);
            entries.push(Entry {
                name,
                kind,
                size: if kind == Kind::File {
                    metadata.len()
                } else {
                    0
                },
                age: age(metadata.modified()),
                mode: metadata.permissions().mode() & 0o7777,
                exact,
                origin: None,
                pin: Some(Pin::of(&metadata)),
            });
        }
        if in_trash {
            for entry in &mut entries {
                entry.origin = ops::origin(&self.places, &entry.name);
            }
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

    fn trash_folder(&self) -> Option<PathBuf> {
        Some(self.places.files())
    }

    fn operate(&self, operation: &Operation) -> Result<Report, String> {
        ops::run(&self.places, operation)
    }
}

/// The start of a file. Only a regular file is opened: opening a pipe or a device can wait
/// for ever. A link is followed to what it leads to. The open does not wait, and what was
/// opened is looked at again, in case a pipe took the place of the file after it was looked at
/// (finding A-56 of the audit of 2026-12-29).
fn read_file(path: &Path) -> io::Result<Preview> {
    if !fs::metadata(path)?.is_file() {
        return Ok(Preview::Special);
    }
    let flags = i32::try_from(OFlags::NONBLOCK.bits()).unwrap_or(0);
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)?;
    let size = file.metadata()?;
    if !size.is_file() {
        return Ok(Preview::Special);
    }
    let mut head = Vec::new();
    file.take(MAX_BYTES as u64).read_to_end(&mut head)?;
    let has_more = size.len() > head.len() as u64;
    Ok(match preview::text(&head, has_more) {
        Some((lines, more)) => Preview::Text { lines, more },
        None => Preview::Binary(size.len()),
    })
}

#[cfg(test)]
mod tests;
