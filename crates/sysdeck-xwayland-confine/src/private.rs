//! The folder that stands in for the runtime directory of the session.

use std::fs::{self, DirBuilder};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;

/// Makes `folder`, in the runtime directory `parent`, for the satellite alone, or finds it as it
/// was left. It must be a real folder (not a link, which would lead the satellite elsewhere), be
/// the user's, like the runtime directory, and be closed to everyone else.
pub fn prepare(parent: &Path, folder: &Path) -> io::Result<()> {
    let owner = fs::metadata(parent)?.uid();
    match DirBuilder::new().mode(0o700).create(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let found = fs::symlink_metadata(folder)?;
    if !found.is_dir() {
        return Err(refused(
            "is not a folder (a link or a file is in its place)",
        ));
    }
    if found.uid() != owner {
        return Err(refused("is not the user's"));
    }
    if found.mode() & 0o077 != 0 {
        return Err(refused("can be reached by others"));
    }
    Ok(())
}

fn refused(why: &str) -> io::Error {
    io::Error::new(ErrorKind::PermissionDenied, why)
}

#[cfg(test)]
mod tests;
