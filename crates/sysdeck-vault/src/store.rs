//! The file of a vault on disk: a folder only the user enters, a file only the user reads, a read
//! that is bounded and a write that never leaves half a file, and never writes over what another
//! program wrote since it was read.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use crate::limits::MAX_FILE;

mod stamp;

pub use stamp::Stamp;
use stamp::guarded;
use sysdeck_turn::Turn;

/// How long a write waits for another one to end.
const WAIT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The name of a vault is 1 to 32 characters of a-z, 0-9, `-` and `_`.
    Name,
    /// The folder or the file is not the user's alone, or is not what it should be.
    Unsafe,
    /// The file is bigger than a vault may be.
    TooBig,
    /// The file is not what it was when it was read: another program wrote it, or took it away.
    Changed,
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Where the vault `name` lives inside `dir`.
pub fn path(dir: &Path, name: &str) -> Result<PathBuf, Error> {
    let ok = (1..=32).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'));
    if ok {
        Ok(dir.join(format!("{name}.vault")))
    } else {
        Err(Error::Name)
    }
}

/// Makes `dir` if it is not there, for the user alone, and checks it is theirs and closed to
/// others.
pub fn prepare(dir: &Path) -> Result<(), Error> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir()
        || meta.mode() & 0o077 != 0
        || meta.uid() != rustix::process::getuid().as_raw()
    {
        return Err(Error::Unsafe);
    }
    Ok(())
}

/// The bytes of the file, at most `MAX_FILE` of them; `None` if there is no file.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    Ok(read_stamped(path)?.map(|(bytes, _)| bytes))
}

/// The bytes of the file and its [`Stamp`], all from the one descriptor that was opened and
/// examined (a link is never followed); `None` if there is no file.
pub fn read_stamped(path: &Path) -> Result<Option<(Vec<u8>, Stamp)>, Error> {
    let file = match guarded().read(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) if error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) => {
            return Err(Error::Unsafe);
        }
        Err(error) => return Err(error.into()),
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.mode() & 0o077 != 0 {
        return Err(Error::Unsafe);
    }
    if meta.len() > MAX_FILE as u64 {
        return Err(Error::TooBig);
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE {
        return Err(Error::TooBig);
    }
    let stamp = Stamp::of(&bytes, &meta);
    Ok(Some((bytes, stamp)))
}

/// Writes `bytes` as the file, whole or not at all, **if the file is still `seen`**: the same
/// file with the same content. Another program that took the same lock waits; one that did not
/// is met by the comparison, made under the lock right before the rename, and the error is
/// `Changed` with nothing written. What was there stays as `<file>.bak`. Gives the stamp of what
/// was written.
pub fn write_if_unchanged(path: &Path, bytes: &[u8], seen: &Stamp) -> Result<Stamp, Error> {
    if bytes.len() > MAX_FILE {
        return Err(Error::TooBig);
    }
    let _turn = Turn::take_for(&sibling(path, "lock"), WAIT)?;
    match read_stamped(path)? {
        Some((_, now)) if now == *seen => write(path, bytes),
        _ => Err(Error::Changed),
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<Stamp, Error> {
    let temp = sibling(path, "tmp");
    let done = write_temp(&temp, bytes).and_then(|stamp| {
        keep_and_replace(path, &temp)?;
        Ok(stamp)
    });
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    let stamp = done?;
    sync_folder(path)?;
    Ok(stamp)
}

/// Writes `bytes` as a file that is not there yet, whole or not at all, and replaces nothing: if
/// the file exists by the time it is put in place (another program made it since the caller
/// looked), the error is `AlreadyExists` and what was there is untouched. Gives its stamp.
pub fn create(path: &Path, bytes: &[u8]) -> Result<Stamp, Error> {
    if bytes.len() > MAX_FILE {
        return Err(Error::TooBig);
    }
    let temp = sibling(path, "tmp");
    // A hard link fails if the name is taken, which a rename would not.
    let done = write_temp(&temp, bytes).and_then(|stamp| {
        fs::hard_link(&temp, path)?;
        Ok(stamp)
    });
    let _ = fs::remove_file(&temp);
    let stamp = done?;
    sync_folder(path)?;
    Ok(stamp)
}

fn write_temp(temp: &Path, bytes: &[u8]) -> io::Result<Stamp> {
    let _ = fs::remove_file(temp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(Stamp::of(bytes, &file.metadata()?))
}

fn keep_and_replace(path: &Path, temp: &Path) -> io::Result<()> {
    let backup = sibling(path, "bak");
    if path.exists() {
        let _ = fs::remove_file(&backup);
        fs::hard_link(path, &backup)?;
    }
    fs::rename(temp, path)
}

/// Takes away what `write_if_unchanged` kept of the file from before (`<file>.bak`), for when
/// it must not outlive the change: it holds the ways in that the file had then. One that is not
/// there is fine. The name is taken away; what the disk held under it is not wiped.
pub fn forget_previous(path: &Path) -> Result<(), Error> {
    let _turn = Turn::take_for(&sibling(path, "lock"), WAIT)?;
    match fs::remove_file(sibling(path, "bak")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    sync_folder(path)
}

fn sync_folder(path: &Path) -> Result<(), Error> {
    let folder = path.parent().ok_or(Error::Unsafe)?;
    File::open(folder)?.sync_all()?;
    Ok(())
}

fn sibling(path: &Path, extension: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}

#[cfg(test)]
mod changed_tests;
#[cfg(test)]
mod tests;
