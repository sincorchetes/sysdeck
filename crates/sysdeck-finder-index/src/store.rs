//! The index as a file: written whole and renamed over the old one, so that a reader never sees
//! half an index, and read with a limit.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{BufWriter, Read};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use crate::error::Error;
use crate::format::{MAX_FILE_BYTES, check, decode, fits_in_file, write_to};
use crate::model::Index;

/// The name of the index in its folder.
pub const FILE_NAME: &str = "index";

/// How much of a file is read: one byte more than an index may take, to tell a file that is too
/// long from one that just fits.
const READ_LIMIT: u64 = MAX_FILE_BYTES + 1;

/// Writes `index` as the file [`FILE_NAME`] of `folder`, which is made if it is not there (only the
/// user can enter it, `0700`); the file is only the user's too (`0600`). It is written to another
/// file of the same folder and renamed over the old one, and the other one is not left behind if
/// anything fails. An index that could not be read back is not written at all.
pub fn write_atomic(folder: &Path, index: &Index) -> Result<(), Error> {
    check(index)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let temporary = folder.join(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
    // One that a pass that was killed left, with the same number, is not ours to keep.
    let _ = fs::remove_file(&temporary);
    let written = put(&temporary, index)
        .and_then(|()| fs::rename(&temporary, folder.join(FILE_NAME)).map_err(Error::from));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// What the file system is given at a time while an index is written.
const WRITE_BUFFER: usize = 64 * 1024;

fn put(path: &Path, index: &Index) -> Result<(), Error> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    let mut out = BufWriter::with_capacity(WRITE_BUFFER, file);
    write_to(index, &mut out)?;
    let file = out
        .into_inner()
        .map_err(|error| Error::Io(error.error().kind()))?;
    // On disk before it is the index: a crash after the rename must not leave an empty file there.
    file.sync_all()?;
    Ok(())
}

/// The index in `path`. It must be a regular file (not a link, not a pipe that would be waited
/// for), no longer than [`MAX_FILE_BYTES`], and an index: anything else is an error.
pub fn load(path: &Path) -> Result<Index, Error> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(Error::NotAFile);
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(Error::NotAFile);
    }
    if !fits_in_file(metadata.len()) {
        return Err(Error::TooBig);
    }
    // The size was said before it was read: a file that grows is not read past the limit.
    let mut bytes = Vec::new();
    file.take(READ_LIMIT).read_to_end(&mut bytes)?;
    decode(&bytes)
}

#[cfg(test)]
mod tests;
