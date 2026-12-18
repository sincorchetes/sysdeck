//! The user's profiles: one `sysctl.d` file each in `~/.config/sysdeck/sysctl`, so a profile
//! can be shared or imported as it is. The files are untrusted: only what is allowed is kept.
//!
//! A profile is changed or deleted only if it is still what the panel listed (`Seen`), checked
//! under a turn with the other writers right before the file is renamed or removed, so a second
//! panel, or a hand, is never written over (`docs/design/toctou-audit.md`, finding 10).

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;
use sysdeck_core::{
    sysctl::{MAX_FILE, Parsed, Settings, builtin, is_name, parse, render},
    turn::Turn,
};

pub const MAX_PROFILES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store(pub PathBuf);

/// What the file of a profile held when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen(String);

impl Seen {
    #[cfg(test)]
    pub fn of(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// A profile of the user, as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub settings: Settings,
    pub seen: Seen,
}

/// The text of a regular file of at most [`MAX_FILE`] bytes.
pub fn read_text(path: &Path) -> io::Result<String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut text = String::new();
    file.take(MAX_FILE as u64 + 1).read_to_string(&mut text)?;
    if text.len() > MAX_FILE {
        return Err(io::Error::other("the file is too large"));
    }
    Ok(text)
}

fn changed() -> io::Error {
    io::Error::new(
        io::ErrorKind::ResourceBusy,
        "the profile changed since it was listed (another panel or an edit): read again",
    )
}

impl Store {
    /// In `$XDG_CONFIG_HOME` or `~/.config`; a variable that is not a full path is not trusted.
    pub fn of_user() -> Option<Self> {
        let full = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let base = full("XDG_CONFIG_HOME").or_else(|| Some(full("HOME")?.join(".config")))?;
        Some(Self(base.join("sysdeck/sysctl")))
    }

    fn path(&self, name: &str) -> io::Result<PathBuf> {
        if !is_name(name) {
            return Err(io::Error::other("not a name a profile can have"));
        }
        Ok(self.0.join(format!("{name}.conf")))
    }

    /// The profiles that can be read, by name.
    pub fn list(&self) -> Vec<Listed> {
        let Ok(entries) = fs::read_dir(&self.0) else {
            return vec![];
        };
        let mut found: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let file = entry.file_name();
                let name = file.to_str()?.strip_suffix(".conf")?;
                (is_name(name) && builtin(name).is_none()).then(|| name.to_owned())
            })
            .take(MAX_PROFILES)
            .filter_map(|name| {
                let text = read_text(&self.path(&name).ok()?).ok()?;
                let settings = parse(&text).settings;
                Some(Listed {
                    name,
                    settings,
                    seen: Seen(text),
                })
            })
            .collect();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        found
    }

    /// Makes a profile that does not exist yet.
    pub fn create(&self, name: &str, settings: &Settings) -> io::Result<()> {
        if builtin(name).is_some() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        let path = self.path(name)?;
        self.make_folder()?;
        write_new(&path, &render(name, settings))
    }

    /// Replaces a profile of the user, through a file renamed over it, if it is still `seen`.
    pub fn save(&self, name: &str, settings: &Settings, seen: Option<&Seen>) -> io::Result<()> {
        let path = self.path(name)?;
        let seen = seen.ok_or_else(unread)?;
        self.make_folder()?;
        let _turn = self.turn(name)?;
        check(&path, seen)?;
        let next = self
            .0
            .join(format!(".{name}.conf.{}.new", std::process::id()));
        let _ = fs::remove_file(&next);
        let renamed = write_new(&next, &render(name, settings)).and_then(|()| {
            fs::File::open(&next)?.sync_all()?;
            fs::rename(&next, &path)
        });
        if renamed.is_err() {
            let _ = fs::remove_file(&next);
        }
        renamed?;
        fs::File::open(&self.0)?.sync_all()
    }

    /// Deletes a profile of the user, if it is still `seen`.
    pub fn delete(&self, name: &str, seen: Option<&Seen>) -> io::Result<()> {
        let path = self.path(name)?;
        let seen = seen.ok_or_else(unread)?;
        let _turn = self.turn(name)?;
        check(&path, seen)?;
        fs::remove_file(path)
    }

    /// Makes a profile from a file, named after it, keeping what is allowed.
    pub fn import(&self, source: &Path) -> io::Result<(String, Parsed)> {
        let name = source
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| io::Error::other("the file has no usable name"))?;
        let parsed = parse(&read_text(source)?);
        if parsed.settings.is_empty() {
            return Err(io::Error::other("it has nothing sysdeck can set"));
        }
        self.create(name, &parsed.settings)?;
        Ok((name.to_owned(), parsed))
    }

    fn make_folder(&self) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.0)
    }

    /// The turn with the other writers of this profile.
    fn turn(&self, name: &str) -> io::Result<Turn> {
        Turn::take(&self.0.join(format!(".{name}.lock")))
    }
}

fn unread() -> io::Error {
    io::Error::other("the profile was not read from a file: nothing was changed")
}

/// Whether the file holds what was listed; if it was taken away or changed, it is `changed`.
fn check(path: &Path, seen: &Seen) -> io::Result<()> {
    match read_text(path) {
        Ok(now) if now == seen.0 => Ok(()),
        Ok(_) => Err(changed()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(changed()),
        Err(e) => Err(e),
    }
}

fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests;
