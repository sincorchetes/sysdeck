//! The files of `/etc/netplan`, and the copies that let a change be put back. A file is written
//! in place where it exists; the folder lets the service make only its own.

use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;

use crate::yaml::File;

const MAX_FILES: usize = 16;
const MAX_FILE: u64 = 64 * 1024;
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

/// Writes a file where it is, or makes it, readable by the service and root only.
fn put(path: &Path, text: &str) -> io::Result<()> {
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

    /// Writes a change, keeping what was there so it can be put back.
    pub fn write(&self, changed: &[File]) -> io::Result<()> {
        for (name, _) in changed {
            if !plain_name(name) {
                return Err(io::Error::other("not a file of netplan"));
            }
            match read_bounded(&self.folder.join(name)) {
                Ok(before) => put(&self.copy(name, BEFORE), &before)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    put(&self.copy(name, ABSENT), "")?;
                }
                Err(e) => return Err(e),
            }
        }
        for (name, text) in changed {
            if let Err(error) = put(&self.folder.join(name), text) {
                self.revert()?;
                return Err(error);
            }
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
            let copy = self.copy(&name, kind);
            if kind == ABSENT {
                match fs::remove_file(self.folder.join(&name)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            } else {
                put(&self.folder.join(&name), &read_bounded(&copy)?)?;
            }
            fs::remove_file(copy)?;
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
