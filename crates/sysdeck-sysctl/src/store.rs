//! The user's profiles: one `sysctl.d` file each in `~/.config/sysdeck/sysctl`, so a profile
//! can be shared or imported as it is. The files are untrusted: only what is allowed is kept.

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;
use sysdeck_core::sysctl::{MAX_FILE, Parsed, Settings, builtin, is_name, parse, render};

pub const MAX_PROFILES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store(pub PathBuf);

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
    pub fn list(&self) -> Vec<(String, Settings)> {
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
                Some((name, parse(&text).settings))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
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

    /// Replaces a profile of the user, through a file renamed over it.
    pub fn save(&self, name: &str, settings: &Settings) -> io::Result<()> {
        let path = self.path(name)?;
        self.make_folder()?;
        let next = path.with_extension("conf.new");
        let _ = fs::remove_file(&next);
        write_new(&next, &render(name, settings))?;
        fs::rename(next, path)
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.path(name)?)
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
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("sysdeck-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Store(dir)
    }

    #[test]
    fn a_profile_is_made_changed_and_deleted_and_never_replaced_by_making_it() {
        let store = store("crud");
        let mut settings = builtin("laptop").unwrap();
        store.create("mine", &settings).unwrap();
        assert!(store.create("mine", &settings).is_err());
        assert!(store.create("laptop", &settings).is_err());
        assert!(store.create("../x", &settings).is_err());
        settings.remove("vm.swappiness");
        store.save("mine", &settings).unwrap();
        assert_eq!(store.list(), [("mine".to_owned(), settings)]);
        store.delete("mine").unwrap();
        assert!(store.list().is_empty());
    }

    #[test]
    fn importing_keeps_what_is_allowed_and_names_the_rest() {
        let store = store("import");
        fs::create_dir_all(&store.0).unwrap();
        let source = store.0.join("db.txt");
        fs::write(&source, "vm.swappiness=1\nkernel.modprobe=/x\n").unwrap();
        let (name, parsed) = store.import(&source).unwrap();
        assert_eq!(name, "db");
        assert_eq!(parsed.left_out, ["kernel.modprobe"]);
        assert_eq!(store.list()[0].1.len(), 1);
        fs::write(&source, "kernel.modprobe=/x\n").unwrap();
        assert!(store.import(&source).is_err());
        fs::write(&source, "#".repeat(MAX_FILE + 1)).unwrap();
        assert!(store.import(&source).is_err());
    }
}
