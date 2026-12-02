//! Taking things out of the trash: back to where they were, or for good. The records of the
//! trash are files that anyone who can write to the user's folder could have changed, so
//! they are small, checked, and never believed beyond what they can safely say.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read},
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

use super::{Report, names::candidates, remove, transfer::relocate, trash::Places};
use crate::model::{Origin, clean};

/// The most bytes of a record that are read: they are a few lines.
const MAX_RECORD: u64 = 4096;
/// The longest path a record can name.
const MAX_PATH: usize = 4096;

/// Puts `name`, from the trash, back where the record says it was. Nothing is replaced: if
/// the place is taken it gets a number, like a paste. The record goes with it.
pub(super) fn restore(places: &Places, name: &str) -> io::Result<()> {
    let note = record_path(places, name);
    let original = original_path(&read_record(&note)?)?;
    let (Some(parent), Some(wanted)) = (original.parent(), original.file_name()) else {
        return Err(refusal("the record has no place to go back to"));
    };
    let wanted = wanted
        .to_str()
        .ok_or_else(|| refusal("its name cannot be put back"))?;
    if !parent.is_dir() {
        return Err(refusal("the folder it came from is gone"));
    }
    let source = places.files().join(name);
    fs::symlink_metadata(&source)?;
    for candidate in candidates(wanted) {
        match relocate(&source, &parent.join(candidate)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
            Ok(()) => {
                let _ = fs::remove_file(&note);
                return Ok(());
            }
        }
    }
    Err(refusal("there are too many with that name where it was"))
}

/// Deletes for good everything the trash holds, and its records.
pub(super) fn empty(places: &Places) -> io::Result<Report> {
    let mut report = Report::default();
    for folder in [places.files(), places.info()] {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match remove(&path) {
                Ok(()) if folder == places.files() => report.done += 1,
                Ok(()) => {}
                Err(error) => report.failure(&entry.file_name().to_string_lossy(), &error),
            }
        }
    }
    Ok(report)
}

/// Takes the record of `name` away when what it was about was deleted for good.
pub(super) fn forget(places: &Places, name: &str) {
    let _ = fs::remove_file(record_path(places, name));
}

/// What the record of `name` says, to be shown; `None` if there is none or it is no good.
pub(crate) fn origin(places: &Places, name: &str) -> Option<Origin> {
    let record = read_record(&record_path(places, name)).ok()?;
    let path = original_path(&record).ok()?;
    let deleted = value(&record, "DeletionDate").unwrap_or_default();
    Some(Origin {
        path: clean(&path.to_string_lossy()),
        deleted: clean(&deleted).chars().take(25).collect(),
    })
}

fn record_path(places: &Places, name: &str) -> PathBuf {
    places.info().join(format!("{name}.trashinfo"))
}

fn read_record(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    File::open(path)?
        .take(MAX_RECORD)
        .read_to_string(&mut text)?;
    Ok(text)
}

/// The value of `key` in the record, the first time it is there.
fn value(record: &str, key: &str) -> Option<String> {
    record
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(str::to_owned)
}

/// The path of the record: it must be a full path with nothing odd in it.
fn original_path(record: &str) -> io::Result<PathBuf> {
    let encoded = value(record, "Path").ok_or_else(|| refusal("the record has no path"))?;
    let path = PathBuf::from(OsString::from_vec(decode(&encoded)?));
    if !path.is_absolute() || path.as_os_str().len() > MAX_PATH {
        return Err(refusal("the record has no usable path"));
    }
    Ok(path)
}

/// URL-unescapes `text`. A NUL, or an escape that is not one, is refused.
fn decode(text: &str) -> io::Result<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = bytes
                .get(at + 1..at + 3)
                .and_then(|pair| std::str::from_utf8(pair).ok())
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| refusal("the record has a bad escape"))?;
            out.push(hex);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    if out.contains(&0) {
        return Err(refusal("the record has a NUL in the path"));
    }
    Ok(out)
}

fn refusal(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

#[cfg(test)]
mod tests;
