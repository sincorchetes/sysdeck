//! The files of `/etc/netplan`, and the copies that let a change be put back. A file is written
//! in place where it exists; the folder lets the service make only its own.

use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;

use crate::yaml::File;

const MAX_FILES: usize = 16;
const MAX_FILE: u64 = 65_536;
/// Copies of a change that waits to be confirmed, and of the last one that was.
const BEFORE: &str = "before";
const ABSENT: &str = "absent";
const PREVIOUS: &str = "previous";

#[derive(Debug, Clone)]
pub struct Disk {
    folder: PathBuf,
    state: PathBuf,
}

fn plain_name(name: &str) -> bool {
    name.ends_with(".yaml")
        && !name.starts_with('.')
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

fn read_bounded(path: &Path) -> io::Result<String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut text = String::new();
    file.take(MAX_FILE + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE {
        return Err(io::Error::other("a file of netplan is too large"));
    }
    Ok(text)
}

/// What a file must have held for a write to be made over it: the text the change was planned
/// on, or that it was not there.
fn changed_since() -> io::Error {
    io::Error::new(
        io::ErrorKind::ResourceBusy,
        "a file of netplan changed since it was read; nothing was written over it",
    )
}

fn bounded(text: &str) -> io::Result<()> {
    if text.len() as u64 > MAX_FILE {
        return Err(io::Error::other("a file of netplan would be too large"));
    }
    Ok(())
}

/// Writes a file where it is, or makes it, readable by the service and root only.
fn put(path: &Path, text: &str) -> io::Result<()> {
    bounded(text)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Writes `text` over a file only if it holds `planned` (`None`: it must not be there). It is
/// checked **on the descriptor that is then written**, so nothing can come between the check and
/// the write: the sticky folder of netplan does not let the service replace a file of root's by a
/// rename, so it is written in place, and the copy made beforehand is what puts it back.
fn put_planned(path: &Path, planned: Option<&str>, text: &str) -> io::Result<()> {
    bounded(text)?;
    let mut options = OpenOptions::new();
    options
        .write(true)
        .mode(0o600)
        .custom_flags(OFlags::NOFOLLOW.bits() as i32);
    let Some(planned) = planned else {
        let mut file = options.create_new(true).open(path).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                changed_since()
            } else {
                e
            }
        })?;
        file.write_all(text.as_bytes())?;
        return file.sync_all();
    };
    let mut file = options.read(true).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut now = String::new();
    (&mut file).take(MAX_FILE + 1).read_to_string(&mut now)?;
    if now != planned {
        return Err(changed_since());
    }
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

impl Disk {
    pub fn new(folder: impl Into<PathBuf>, state: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            state: state.into(),
        }
    }

    /// The YAML files, in the order netplan reads them.
    pub fn read(&self) -> io::Result<Vec<File>> {
        let mut names: Vec<String> = fs::read_dir(&self.folder)?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| plain_name(n))
            .collect();
        if names.len() > MAX_FILES {
            return Err(io::Error::other("netplan has too many files"));
        }
        names.sort();
        names
            .into_iter()
            .map(|name| {
                let text = read_bounded(&self.folder.join(&name))?;
                Ok((name, text))
            })
            .collect()
    }

    fn copy(&self, name: &str, kind: &str) -> PathBuf {
        self.state.join(format!("{name}.{kind}"))
    }

    /// Writes a change that was planned on the files `planned` (what `read` gave), keeping that
    /// text so it can be put back. A file that is not what the plan was made on is refused, so the
    /// change never writes over an edit made by someone else, and if it fails half way only the
    /// files it already wrote are put back. The undoing itself compares nothing (decided
    /// 2026-12-27): after a stop in the middle of a write the file is neither text, and it must
    /// be put back all the same. An edit made by hand during the trial is lost with it.
    pub fn write(&self, planned: &[File], changed: &[File]) -> io::Result<()> {
        let base = |name: &str| {
            planned
                .iter()
                .find(|(planned, _)| planned == name)
                .map(|(_, text)| text.as_str())
        };
        for (name, _) in changed {
            if !plain_name(name) {
                return Err(io::Error::other("not a file of netplan"));
            }
            match base(name) {
                Some(before) => put(&self.copy(name, BEFORE), before)?,
                None => put(&self.copy(name, ABSENT), "")?,
            }
        }
        for (written, (name, text)) in changed.iter().enumerate() {
            let done = put_planned(&self.folder.join(name), base(name), text);
            if let Err(error) = done {
                let _ = self.undo(changed.get(..written).unwrap_or(changed));
                self.forget_copies(changed);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Puts back the files of `written`, which this change wrote, and nothing else.
    fn undo(&self, written: &[File]) -> io::Result<()> {
        for (name, _) in written {
            let kind = if self.copy(name, ABSENT).exists() {
                ABSENT
            } else {
                BEFORE
            };
            self.put_back(name, kind)?;
        }
        Ok(())
    }

    fn forget_copies(&self, changed: &[File]) {
        for (name, _) in changed {
            for kind in [BEFORE, ABSENT] {
                let _ = fs::remove_file(self.copy(name, kind));
            }
        }
    }

    /// Puts back what a change replaced in one file, or takes away what it made.
    fn put_back(&self, name: &str, kind: &str) -> io::Result<()> {
        if kind == ABSENT {
            match fs::remove_file(self.folder.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        } else {
            put(
                &self.folder.join(name),
                &read_bounded(&self.copy(name, kind))?,
            )?;
        }
        Ok(())
    }

    /// The copies of a change nobody has confirmed: the file they are of, and their kind.
    fn pending_copies(&self) -> Vec<(String, &'static str)> {
        let Ok(entries) = fs::read_dir(&self.state) else {
            return vec![];
        };
        entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|copy| {
                [BEFORE, ABSENT].into_iter().find_map(|kind| {
                    let name = copy.strip_suffix(kind)?.strip_suffix('.')?;
                    plain_name(name).then(|| (name.to_owned(), kind))
                })
            })
            .collect()
    }

    pub fn pending(&self) -> bool {
        !self.pending_copies().is_empty()
    }

    /// Puts back what a change replaced, and takes away what it made.
    pub fn revert(&self) -> io::Result<()> {
        for (name, kind) in self.pending_copies() {
            self.put_back(&name, kind)?;
            fs::remove_file(self.copy(&name, kind))?;
        }
        Ok(())
    }

    /// Keeps the change. The text it replaced stays as the previous one.
    pub fn confirm(&self) -> io::Result<()> {
        for (name, kind) in self.pending_copies() {
            let copy = self.copy(&name, kind);
            if kind == BEFORE {
                fs::rename(copy, self.copy(&name, PREVIOUS))?;
            } else {
                fs::remove_file(copy)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
