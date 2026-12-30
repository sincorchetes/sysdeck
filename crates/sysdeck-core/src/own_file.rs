//! Files of the user or of a service that two writers may change.
//!
//! [`replace`] writes a file that the packaging makes and gives to the group of a service: in
//! place, never created, because the service cannot make files in the folder it is in.
//!
//! [`update`] changes a file of the user that two programs read, change and write whole (the
//! panel and the compositor, for `input.conf`): one turn between the writers that take it, and
//! a comparison with what was read right before the rename for the ones that do not.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;

use sysdeck_turn::Turn;

/// How many times a change is made again on a file that changed under it.
pub const ATTEMPTS: usize = 8;

/// Makes the file hold `text`, in place. Nothing is renamed, so it is done so that it is never
/// left empty or cut (finding A-66 of the audit of 2026-12-29):
///
/// - one writer at a time: the file itself is locked (`flock`), since `zbus` may run two calls
///   of a service at once;
/// - the room is taken first (`fallocate`, keeping the size): a disk that is full fails the
///   change before anything is written, and the file is as it was;
/// - the new text is written over the old in one write, made as long as the old with line
///   breaks, and only then is the file cut to it. A process killed in between leaves the new
///   text and some empty lines, which a file of settings reads as nothing.
///
/// The text is a file of settings: lines, where an empty line means nothing.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    let file = OpenOptions::new()
        .write(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)?;
    let old = file.metadata()?.len();
    let new = text.len() as u64;
    reserve(&file, old.max(new))?;
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(
        usize::try_from(old.max(new)).map_err(io::Error::other)?,
        b'\n',
    );
    std::os::unix::fs::FileExt::write_all_at(&file, &bytes, 0)?;
    file.sync_data()?;
    file.set_len(new)?;
    file.sync_all()
}

/// Takes the blocks for `length` bytes of the file without changing its size. A file system
/// that cannot (`EOPNOTSUPP`) is written as before.
fn reserve(file: &File, length: u64) -> io::Result<()> {
    if length == 0 {
        return Ok(());
    }
    match rustix::fs::fallocate(file, rustix::fs::FallocateFlags::KEEP_SIZE, 0, length) {
        Err(rustix::io::Errno::OPNOTSUPP) => Ok(()),
        done => done.map_err(io::Error::from),
    }
}

/// Makes the file what `change` says, given what the file holds now (`None` if it is not
/// there). If the file changes between the read and the rename (a writer that does not wait its
/// turn), what was read is dropped and `change` is asked again about the new file, at most
/// [`ATTEMPTS`] times. `change` returns an error to stop without writing (a line it does not
/// understand), and that error is returned as it is.
///
/// The file must be a regular file (a link is refused), at most `max` bytes. It is written
/// through a file of its own in the same folder (`create_new`, 0600, never following a link),
/// written to the disk and renamed over it, so a crash leaves one or the other.
pub fn update(
    path: &Path,
    max: u64,
    mut change: impl FnMut(Option<&[u8]>) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let _turn = Turn::take(&folder.join(format!(".{name}.lock")))?;
    for _ in 0..ATTEMPTS {
        let seen = read(path, max)?;
        let wanted = change(seen.as_deref())?;
        if write_if_unchanged(path, &wanted, &seen, max)? {
            return Ok(());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "the file keeps changing under the writer",
    ))
}

/// The bytes of the file, none if there is no file, at most `max`.
fn read(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    // Never wait for the other end of a pipe someone put where the file should be, and never
    // follow a link.
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.union(OFlags::NOFOLLOW).bits() as i32)
        .open(path);
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(io::Error::other(format!("longer than {max} bytes")));
    }
    Ok(Some(bytes))
}

/// `Ok(false)` says the file is not what was `seen` and nothing was written.
fn write_if_unchanged(
    path: &Path,
    bytes: &[u8],
    seen: &Option<Vec<u8>>,
    max: u64,
) -> io::Result<bool> {
    if bytes.len() as u64 > max {
        return Err(io::Error::other(format!("longer than {max} bytes")));
    }
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    let temporary = temporary_of(path, folder);
    let result = write_temporary(&temporary, bytes).and_then(|()| {
        if read(path, max).ok().as_ref() != Some(seen) {
            return Ok(false);
        }
        fs::rename(&temporary, path).map(|()| true)
    });
    if !matches!(result, Ok(true)) {
        let _ = fs::remove_file(&temporary);
    } else {
        File::open(folder)?.sync_all()?;
    }
    result
}

fn temporary_of(path: &Path, folder: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    folder.join(format!(".{name}.{}.tmp", std::process::id()))
}

fn write_temporary(temporary: &Path, bytes: &[u8]) -> io::Result<()> {
    // A stale file of an earlier crash of this process id is removed, never followed.
    let _ = fs::remove_file(temporary);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(OFlags::NOFOLLOW.bits() as i32)
        .open(temporary)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod replace_tests;
