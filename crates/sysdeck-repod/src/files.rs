//! The only code that touches the disk: write a repository and its key without ever replacing
//! anything, and take them away.

use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use sysdeck_core::repository::{
    Family, Key, Name, Repository, apt,
    edit::{self, Changes},
};

/// Where the copies of changed files are kept, from the root of the system.
const BACKUPS: &str = "var/lib/sysdeck-repo";
/// Where apt keeps its sources, from the root of the system.
const APT: &str = "etc/apt";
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

    /// Whether the dnf repository `id` is in exactly one file.
    pub fn has(&self, id: &str) -> bool {
        edit::find(&self.root.join(Family::Dnf.folders().0), id).is_some()
    }

    /// Changes the section of the dnf repository `id`. The file is written where it is, keeping
    /// its owner (the folder's sticky bit forbids putting another in its place), after a copy of
    /// what it said is saved; if writing fails, that is put back.
    pub fn edit(&self, id: &str, changes: &Changes) -> io::Result<()> {
        let _one = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let not_found = || io::Error::from(io::ErrorKind::NotFound);
        let (path, old) =
            edit::find(&self.root.join(Family::Dnf.folders().0), id).ok_or_else(not_found)?;
        let new = edit::edit(&old, id, changes).ok_or_else(not_found)?;
        self.save(&path, &old, &new)
    }

    /// The apt file `file`, if the entry `was` is in it as it is said.
    fn apt_file(&self, file: &str, was: &str) -> io::Result<(PathBuf, bool, String)> {
        apt::find(&self.root.join(APT), file)
            .filter(|(_, deb822, text)| apt::replace(text, *deb822, was, None).is_some())
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    pub fn has_apt(&self, file: &str, was: &str) -> bool {
        self.apt_file(file, was).is_ok()
    }

    /// Puts `new` where the entry `was` of an apt file is, or takes it away. The file stays,
    /// even with nothing left in it: the sticky bit keeps those the service did not make.
    pub fn change_apt(&self, file: &str, was: &str, new: Option<&str>) -> io::Result<()> {
        let _one = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let (path, deb822, old) = self.apt_file(file, was)?;
        let text = apt::replace(&old, deb822, was, new)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        self.save(&path, &old, &text)
    }

    /// Writes a file that is there after keeping a copy; if writing fails, that is put back.
    /// `old` is what the change was planned on: if the file says something else by now (the
    /// package manager, or the user, wrote it since), nothing is written.
    fn save(&self, path: &Path, old: &str, new: &str) -> io::Result<()> {
        let mut file = open_unchanged(path, old)?;
        self.back_up(path, old)?;
        replace_content(&mut file, new).inspect_err(|_| {
            let _ = overwrite(path, old);
        })
    }

    /// What a file said before it was changed, under `/var/lib/sysdeck-repo`.
    fn back_up(&self, path: &Path, text: &str) -> io::Result<()> {
        let folder = self.root.join(BACKUPS);
        fs::create_dir_all(&folder)?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("repo");
        fs::write(folder.join(format!("{name}.before")), text)
    }

    /// Takes away the repository file and its key. `NotFound` when there is neither.
    pub fn remove(&self, family: Family, name: &Name) -> io::Result<()> {
        let _one = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let (file, key_file) = family.paths(name);
        let mut found = false;
        // The repository first, and then its key file. With apt the key is trusted only for the
        // repository that names it (`signed-by`), so nothing of it is left; with dnf, a key
        // that was used once was imported by rpm, which goes on trusting it for any package,
        // and only root can take it away: the panel says so (finding A-22).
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

/// New text for a file that is there: its owner and mode stay. Links are not followed.
fn overwrite(path: &Path, text: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)?;
    replace_content(&mut file, text)
}

/// The file opened for writing, if it still says exactly `expected`: the check is made on the
/// descriptor that is then written, so the file cannot be swapped in between.
fn open_unchanged(path: &Path, expected: &str) -> io::Result<fs::File> {
    use io::Read;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)?;
    let mut now = Vec::new();
    // One byte more than expected is enough to tell that it grew.
    (&mut file)
        .take((expected.len() as u64).saturating_add(1))
        .read_to_end(&mut now)?;
    if now == expected.as_bytes() {
        Ok(file)
    } else {
        Err(io::Error::new(
            io::ErrorKind::ResourceBusy,
            "the repository file changed while it was being edited; try again",
        ))
    }
}

fn replace_content(file: &mut fs::File, text: &str) -> io::Result<()> {
    use io::Seek;
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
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
