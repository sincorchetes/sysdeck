//! Where the `color` file is and how it is read and written: all of the user alone. It is
//! written whole through a file of its own renamed over it, so it is never read halfway.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::wish::{Wish, parse, render};

/// The longest `color` file that is read; sysdeck writes less than a kilobyte.
pub const MAX_FILE_BYTES: usize = 64 * 1024;

/// `~/.config/sysdeck/color`, or `$XDG_CONFIG_HOME/sysdeck/color`.
pub fn config_file() -> Option<PathBuf> {
    in_environment(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

/// The file for these values of `XDG_CONFIG_HOME` and `HOME`; one that is not an absolute
/// path is not taken.
fn in_environment(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |name: Option<OsString>| name.map(PathBuf::from).filter(|p| p.is_absolute());
    let config = absolute(config).or_else(|| absolute(home).map(|home| home.join(".config")))?;
    Some(config.join("sysdeck").join("color"))
}

/// What is in a regular file of at most `most` bytes; a longer one is an error, not cut.
pub fn read_bounded(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is not a file"));
    }
    let mut bytes = Vec::new();
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    file.take(limit).read_to_end(&mut bytes)?;
    if bytes.len() > most {
        return Err(io::Error::other("it is too big"));
    }
    Ok(bytes)
}

/// What the file wants; a file that is not there wants nothing.
pub fn read(path: &Path) -> io::Result<Wish> {
    match read_bounded(path, MAX_FILE_BYTES) {
        Ok(bytes) => Ok(parse(&String::from_utf8_lossy(&bytes))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Wish::default()),
        Err(error) => Err(error),
    }
}

/// Writes the whole file, and the folder if it is not there, for the user alone.
pub fn write(path: &Path, wish: &Wish) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let temporary = folder.join(format!(".color.{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    let written = file.write_all(render(wish).as_bytes());
    let renamed = written.and_then(|()| fs::rename(&temporary, path));
    if renamed.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    renamed
}

#[cfg(test)]
mod tests;
