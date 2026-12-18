//! The file of the configuration on disk: reading it bounded, and writing it whole, only if it
//! is still what the writer read. Two programs may change it at the same time (the panels, the
//! settings, the power module), and one must never silently undo the other.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use rustix::fs::{FlockOperation, OFlags, flock};
use toml::Table;

use super::{Config, MAX_BYTES};

/// What was in the file when it was read: its bytes, none if there is no file, or why it cannot
/// be used. Two of these are equal only if the file did not change in between.
pub(super) type Seen = Result<Option<Vec<u8>>, String>;

/// How many times a change is made again on a file that changed under it.
pub(super) const ATTEMPTS: usize = 8;

/// The bytes of the file, at most [`MAX_BYTES`].
pub(super) fn bytes(path: &Path) -> Seen {
    // Never wait for the other end of a pipe someone put where the file should be.
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path);
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("it is not a regular file".to_owned());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("it is longer than {MAX_BYTES} bytes"));
    }
    Ok(Some(bytes))
}

/// The table the bytes say, empty if there is no file. It is only returned if it is also a
/// configuration whose every key has the type it should: one wrong value costs the whole file.
pub(super) fn parse_table(seen: &Seen) -> Result<Table, String> {
    let Some(bytes) = seen.as_ref().map_err(Clone::clone)? else {
        return Ok(Table::new());
    };
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let table: Table = toml::from_str(text).map_err(|e| e.message().to_owned())?;
    table
        .clone()
        .try_into::<Config>()
        .map_err(|e| e.message().to_owned())?;
    Ok(table)
}

/// Keeps the writers of one file one after the other for as long as it lives. Only programs that
/// take it are held back; the ones that do not are met by [`write_if_unchanged`].
pub(super) struct Turn {
    /// The lock goes when the file is closed.
    _held: File,
}

impl Turn {
    pub(super) fn take(target: &Path) -> io::Result<Self> {
        let folder = folder_of(target)?;
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(folder.join(format!(".{name}.lock")))?;
        flock(&file, FlockOperation::LockExclusive).map_err(io::Error::from)?;
        Ok(Self { _held: file })
    }
}

fn folder_of(target: &Path) -> io::Result<&Path> {
    target
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))
}

/// Writes `text` over `target` through a file of its own that is renamed over it (a crash never
/// leaves half a file, and only the user can read it), but only if the file is still `seen`.
/// `Ok(false)` says it changed and nothing was written. What could not be understood is kept as
/// `<file>.broken`.
pub(super) fn write_if_unchanged(
    target: &Path,
    text: &str,
    seen: &Seen,
    keep_as_broken: bool,
) -> io::Result<bool> {
    let temporary = folder_of(target)?.join(format!(".config.toml.{}", std::process::id()));
    let result = write_temporary(&temporary, text).and_then(|()| {
        if bytes(target) != *seen {
            return Ok(false);
        }
        if keep_as_broken {
            keep(target);
        }
        fs::rename(&temporary, target).map(|()| true)
    });
    if !matches!(result, Ok(true)) {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn write_temporary(temporary: &Path, text: &str) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(temporary)
        .and_then(|mut file| file.write_all(text.as_bytes()))
}

fn keep(target: &Path) {
    let broken: PathBuf = target.with_extension("toml.broken");
    let _ = fs::remove_file(&broken);
    let _ = fs::hard_link(target, broken);
}
