//! The one file that is written: the user's `mimeapps.list`.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::dirs::Dirs;
use crate::error::Error;
use crate::limits::MAX_FILE;
use crate::mimeapps::MimeApps;
use crate::textfile::read_text;

/// The user's `mimeapps.list`; no file is the same as an empty one. A file that is over a
/// bound or is not text is an error, and is never overwritten by a save made from nothing.
pub fn load_user(dirs: &Dirs) -> Result<MimeApps, Error> {
    match read_text(&dirs.user_file(), MAX_FILE)? {
        Some(text) => MimeApps::parse(&text),
        None => Ok(MimeApps::default()),
    }
}

/// Writes `new` as the user's `mimeapps.list`, whole or not at all: a temporary file in the
/// same folder (mode `0600`), synced, then renamed over the file. `loaded` is what the user
/// looked at; if the file is not that any more the write is refused with [`Error::Changed`].
/// A symlink in its place is replaced by a regular file.
pub fn save_user(dirs: &Dirs, loaded: &MimeApps, new: &MimeApps) -> Result<(), Error> {
    let text = new.to_text();
    if text.len() > MAX_FILE {
        return Err(Error::TooBig);
    }
    if load_user(dirs)? != *loaded {
        return Err(Error::Changed);
    }
    let path = dirs.user_file();
    let folder = dirs.config_home.as_path();
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let temp = temp_name(&path);
    let done = write_temp(&temp, text.as_bytes()).and_then(|()| fs::rename(&temp, &path));
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    done?;
    sync_folder(folder)
}

fn temp_name(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    PathBuf::from(name)
}

fn write_temp(temp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let _ = fs::remove_file(temp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn sync_folder(folder: &Path) -> Result<(), Error> {
    File::open(folder)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests;
