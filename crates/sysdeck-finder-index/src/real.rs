//! The file system of the machine, for the walk.

use std::fs::{self, DirEntry};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::fs::{Filesystem, Found, Listing};
use crate::model::Kind;

pub struct RealFilesystem;

impl Filesystem for RealFilesystem {
    fn entries(&self, directory: &Path, limit: usize) -> io::Result<Listing> {
        Ok(collect(fs::read_dir(directory)?.map(found_of), limit))
    }

    fn device(&self, path: &Path) -> io::Result<u64> {
        Ok(fs::symlink_metadata(path)?.dev())
    }
}

/// What an entry of a directory is, without following a link: a link is `Other`.
fn found_of(entry: io::Result<DirEntry>) -> io::Result<Found> {
    let entry = entry?;
    let file_type = entry.file_type()?;
    let kind = if file_type.is_dir() {
        Kind::Directory
    } else if file_type.is_file() {
        Kind::File
    } else {
        Kind::Other
    };
    Ok(Found {
        name: entry.file_name(),
        kind,
    })
}

/// A listing of the names that come, at most `limit` of them, and the ones that could not be given
/// counted. It stops at the first name after the limit, which is enough to say that there is more: a
/// directory of millions is not read to its end.
fn collect(names: impl Iterator<Item = io::Result<Found>>, limit: usize) -> Listing {
    let mut listing = Listing::default();
    for name in names {
        match name {
            Err(_) => listing.unreadable += 1,
            Ok(_) if listing.found.len() == limit => {
                listing.cut = true;
                break;
            }
            Ok(found) => listing.found.push(found),
        }
    }
    listing
}

#[cfg(test)]
mod tests;
