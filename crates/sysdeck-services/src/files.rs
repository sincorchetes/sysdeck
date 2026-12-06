//! Writing a unit file into the folder of the user's own units. This is the one place that
//! writes to disk: `std::fs`, as the user, with no spawned process. A file is only ever made, never
//! replaced, so a unit that exists is not lost to a new one of the same name.

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};

/// The most a unit file the panel made can hold; a bigger one is not one of ours.
const MAX_UNIT: u64 = 4096;

pub struct UnitDir(PathBuf);

impl UnitDir {
    /// `$XDG_CONFIG_HOME/systemd/user`, or `~/.config/systemd/user`: where the user's own
    /// manager looks. A variable that is not a full path is not trusted.
    pub fn of_user() -> Result<Self, String> {
        let full = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let config = full("XDG_CONFIG_HOME")
            .or_else(|| full("HOME").map(|home| home.join(".config")))
            .ok_or("the folder of the user's units is not known")?;
        Ok(Self(config.join("systemd/user")))
    }

    #[cfg(test)]
    pub fn at(path: &std::path::Path) -> Self {
        Self(path.to_path_buf())
    }

    /// Whether a file of that name is there.
    pub fn has(&self, name: &str) -> bool {
        is_plain(name) && self.0.join(name).symlink_metadata().is_ok()
    }

    /// The text of the file `name`, if it is a regular file (never a link) of a size a unit
    /// file the panel made could have.
    pub fn read(&self, name: &str) -> Option<String> {
        if !is_plain(name) {
            return None;
        }
        let path = self.0.join(name);
        let meta = path.symlink_metadata().ok()?;
        (meta.is_file() && meta.len() <= MAX_UNIT).then_some(())?;
        fs::read_to_string(path).ok()
    }

    /// Takes away a file that was just made, as when systemd did not accept it.
    pub fn remove(&self, name: &str) -> Result<(), String> {
        if !is_plain(name) {
            return Err("that is not the name of a unit file".into());
        }
        fs::remove_file(self.0.join(name)).map_err(|e| format!("cannot remove {name}: {e}"))
    }

    /// Makes the file `name` with `text`, and says where it is. It is an error if it exists.
    pub fn write(&self, name: &str, text: &str) -> Result<PathBuf, String> {
        if !is_plain(name) {
            return Err("that is not the name of a unit file".into());
        }
        fs::create_dir_all(&self.0).map_err(|e| format!("cannot make the folder: {e}"))?;
        let path = self.0.join(name);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&path)
            .map_err(|e| match e.kind() {
                ErrorKind::AlreadyExists => format!("{name} already exists"),
                _ => format!("cannot make {name}: {e}"),
            })?;
        if let Err(e) = file.write_all(text.as_bytes()) {
            let _ = fs::remove_file(&path);
            return Err(format!("cannot write {name}: {e}"));
        }
        Ok(path)
    }
}

/// One step of plain characters: no folder, no hidden file.
fn is_plain(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@');
    !name.is_empty() && !name.starts_with('.') && name.chars().all(plain)
}

#[cfg(test)]
mod tests;
