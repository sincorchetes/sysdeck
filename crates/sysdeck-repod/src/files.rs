//! The only code that touches the disk: write a repository and its key without ever replacing
//! anything, and take them away.

use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use sysdeck_core::repository::{Family, Key, Name, Repository};

/// Most of `os-release` read.
const MAX_OS_RELEASE: u64 = 8 * 1024;

pub struct Disk {
    root: PathBuf,
    /// One change at a time: two with the same name would share their drafts, and one could
    /// leave the key of the other.
    changing: Mutex<()>,
}

impl Default for Disk {
    fn default() -> Self {
        Self::under("/")
    }
}

impl Disk {
    /// A system whose root is `root`: the tests use a folder of their own.
    pub fn under(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            changing: Mutex::new(()),
        }
    }

    pub fn family(&self) -> Option<Family> {
        use io::Read;
        let file = ["etc/os-release", "usr/lib/os-release"]
            .iter()
            .find_map(|p| fs::File::open(self.root.join(p)).ok())?;
        let mut text = String::new();
        file.take(MAX_OS_RELEASE).read_to_string(&mut text).ok()?;
        Family::of_os_release(&text)
    }

    /// Writes the key and then the repository file. Neither may exist; if the second cannot be
    /// written the first is taken away.
    pub fn add(&self, repository: &Repository, key: &Key) -> io::Result<()> {
        let _one = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let (file, key_file) = repository.family.paths(&repository.name);
        let (file, key_file) = (self.root.join(file), self.root.join(key_file));
        if file.symlink_metadata().is_ok() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        create(&key_file, &key.armored())?;
        create(&file, &repository.file()).inspect_err(|_| {
            let _ = fs::remove_file(&key_file);
        })
    }

    /// Takes away the repository file and its key. `NotFound` when there is neither.
    pub fn remove(&self, family: Family, name: &Name) -> io::Result<()> {
        let _one = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let (file, key_file) = family.paths(name);
        let mut found = false;
        // The repository first: a key with no repository trusts nothing.
        for path in [file, key_file] {
            match fs::remove_file(self.root.join(path)) {
                Ok(()) => found = true,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        found
            .then_some(())
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

/// A new file, readable by all, that appears whole or not at all and replaces nothing.
fn create(path: &Path, text: &str) -> io::Result<()> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    // Not a name the package manager reads.
    let draft = path.with_file_name(format!(".{name}.draft"));
    let _ = fs::remove_file(&draft);
    let written = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&draft)?;
        file.set_permissions(fs::Permissions::from_mode(0o644))?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        // A hard link fails if the name is taken, which a rename would not.
        fs::hard_link(&draft, path)
    })();
    let _ = fs::remove_file(&draft);
    written
}

#[cfg(test)]
mod tests;
