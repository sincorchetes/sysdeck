//! The trash of the user, as the freedesktop specification has it: the thing goes to
//! `Trash/files` and a `.trashinfo` file in `Trash/info` says where it came from, so any
//! file manager can put it back.

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{names::candidates, transfer::relocate};
use crate::model::start_folder;

/// The places of the user that matter here.
#[derive(Debug, Clone)]
pub struct Places {
    home: PathBuf,
    trash: PathBuf,
}

impl Places {
    pub fn new(home: PathBuf, trash: PathBuf) -> Self {
        Self { home, trash }
    }

    /// The home folder, and the trash in `$XDG_DATA_HOME` (or `~/.local/share`).
    pub fn of_user() -> Self {
        let home = start_folder();
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        Self::new(home, data.join("Trash"))
    }

    /// Where what was sent to the trash is kept, and where its records are.
    pub fn files(&self) -> PathBuf {
        self.trash.join("files")
    }

    pub fn info(&self) -> PathBuf {
        self.trash.join("info")
    }

    /// Whether `path` is the home folder or holds it: those are never taken away.
    pub(super) fn protects(&self, path: &Path) -> bool {
        self.home.starts_with(path)
    }
}

/// Sends `path` to the trash.
pub(super) fn send(places: &Places, path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(refusal("only a full path can be sent to the trash"));
    }
    if path.starts_with(&places.trash) {
        return Err(refusal("it is in the trash already: delete it for good"));
    }
    fs::symlink_metadata(path)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| refusal("this name cannot be recorded in the trash"))?;
    let (files, info) = (places.files(), places.info());
    for folder in [&files, &info] {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    let record = record(path, SystemTime::now());
    for candidate in candidates(name) {
        let note = info.join(format!("{candidate}.trashinfo"));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&note) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let moved = file
            .write_all(record.as_bytes())
            .and_then(|()| relocate(path, &files.join(&candidate)));
        match moved {
            Ok(()) => return Ok(()),
            Err(error) => {
                let _ = fs::remove_file(&note);
                if error.kind() != io::ErrorKind::AlreadyExists {
                    return Err(error);
                }
            }
        }
    }
    Err(refusal("the trash has too many with that name"))
}

fn refusal(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

/// The text of the `.trashinfo` file.
fn record(path: &Path, now: SystemTime) -> String {
    let seconds = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encode(path),
        date(seconds)
    )
}

/// The path as the specification writes it: URL-escaped, with the slashes left alone.
fn encode(path: &Path) -> String {
    path.as_os_str()
        .as_bytes()
        .iter()
        .map(|&byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// `2026-12-02T15:04:05`, in UTC (the machine's time zone is not known without `unsafe`
/// or another dependency, and a file manager that restores the file does not need it).
fn date(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (seconds % 86_400 / 3600, seconds % 3600 / 60, seconds % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

#[cfg(test)]
mod tests;
