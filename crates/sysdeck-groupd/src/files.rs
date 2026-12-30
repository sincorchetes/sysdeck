//! The only code that touches the disk. `/etc` is not writable by this service, so it cannot make
//! a new file and rename it over the old one, as `groupadd` does: it writes **in place**, and
//! makes that safe by keeping what the files said before in its own folder of state, and putting it
//! back if it is found, when it starts, with a change that was cut short.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::{FileExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use rustix::fs::OFlags;
use sysdeck_confine::{Confined, Place, confine_places, say_allowed};
use sysdeck_core::group_file::{self, Edit, Person, Refusal};

/// Where the copies of the files are kept, from the root of the system.
const STATE: &str = "var/lib/sysdeck-group";
/// The files, by the name of their copies, from `etc`.
const FILES: [&str; 2] = ["group", "gshadow"];
/// The most read of any file.
const MAX_BYTES: u64 = 1024 * 1024;

/// Why a change was not made.
#[derive(Debug)]
pub enum Failure {
    /// The rules say no.
    Refused(Refusal),
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

pub struct Disk {
    root: PathBuf,
    /// One change at a time: the files are read and written whole.
    changing: Mutex<()>,
}

impl Default for Disk {
    fn default() -> Self {
        Self::under("/")
    }
}

/// What a change would do to a file: how it was and how it would be.
struct Pending {
    name: &'static str,
    file: File,
    old: String,
    new: String,
}

impl Disk {
    /// A system whose root is `root`: the tests use a folder of their own.
    pub fn under(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            changing: Mutex::new(()),
        }
    }

    fn etc(&self, name: &str) -> PathBuf {
        self.root.join("etc").join(name)
    }

    fn state(&self) -> PathBuf {
        self.root.join(STATE)
    }

    /// From now on this process can write no file but the group files that are there and its own
    /// folder of copies (Landlock, `sysdeck-confine`): what `ProtectSystem=strict` gave, with no mount
    /// over `/etc/gshadow`, which SELinux does not let systemd do. **A kernel with no Landlock is an
    /// error**: nothing else holds the disk back, so the service does not run without it.
    pub fn confine(&self) -> Result<String, Box<dyn std::error::Error>> {
        let state = self.state();
        fs::create_dir_all(&state)?;
        let files: Vec<PathBuf> = FILES
            .iter()
            .map(|name| self.etc(name))
            .filter(|path| path.exists())
            .collect();
        let mut places: Vec<Place<'_>> = files.iter().map(|path| Place::File(path)).collect();
        places.push(Place::Folder(&state));
        let result = confine_places(&places);
        if matches!(result, Ok(Confined::Not)) {
            return Err(
                "this kernel has no Landlock: the disk would be open to this service".into(),
            );
        }
        Ok(say_allowed(
            &result,
            "it can write only the group files and its own folder",
        ))
    }

    /// The people of `/etc/passwd`: what the rules need to know who may be put in a group.
    fn people(&self) -> io::Result<Vec<Person>> {
        let text = read_bounded(File::open(self.etc("passwd"))?)?;
        Ok(text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split(':');
                let name = fields.next().filter(|n| !n.is_empty())?;
                let uid = fields.nth(1)?.parse().ok()?;
                let gid = fields.next()?.parse().ok()?;
                Some(Person {
                    name: name.to_owned(),
                    uid,
                    gid,
                })
            })
            .collect())
    }

    /// Whether `edit` could be done now, without doing it. A request that cannot be done is
    /// refused before polkit is asked.
    pub fn check(&self, edit: &Edit) -> Result<(), Failure> {
        let _guard = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        self.plan(edit, false).map(|_| ())
    }

    /// Does `edit`, after checking it again against what the files say now.
    pub fn apply(&self, edit: &Edit) -> Result<(), Failure> {
        let _guard = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let plan = self.plan(edit, true)?;
        let state = self.state();
        fs::create_dir_all(&state)?;
        let written = write_all(&state, &plan);
        // A change that failed is undone now, not at the next start: the copies are left for
        // `recover` only if even that cannot be done.
        if written.is_ok() || undo(&plan).is_ok() {
            // The change is done or undone: copies that could not be put away only make the
            // next start look again.
            let _ = forget(&state);
        }
        Ok(written?)
    }

    /// Works out what the files would become. With `lock` the files are opened for writing and
    /// locked, which is what a change needs; without it they are only read.
    fn plan(&self, edit: &Edit, lock: bool) -> Result<Vec<Pending>, Failure> {
        let people = self.people()?;
        let mut plan = Vec::new();
        for name in FILES {
            let path = self.etc(name);
            // `gshadow` is kept only where the machine has one.
            if name == "gshadow" && !path.exists() {
                continue;
            }
            let file = open(&path, lock)?;
            lock::take_if(lock, &file)?;
            let old = read_bounded(file.try_clone()?)?;
            let new = if name == "group" {
                group_file::apply(&old, edit, &people)?
            } else {
                group_file::apply_gshadow(&old, edit)?
            };
            plan.push(Pending {
                name,
                file,
                old,
                new,
            });
        }
        Ok(plan)
    }
}

/// Writes the copies, and then the new text of each file.
fn write_all(state: &Path, plan: &[Pending]) -> io::Result<()> {
    // What each file said, what it will say and which file it is are kept before the first is
    // touched (`recover`).
    for p in plan {
        keep(state, p.name, "old", &p.old)?;
        keep(state, p.name, "new", &p.new)?;
        keep(state, p.name, "inode", &inode_of(&p.file)?)?;
    }
    plan.iter()
        .try_for_each(|p| write_in_place(&p.file, &p.new))
}

/// Puts what each file said before back, all of them, so a change is never left half done.
fn undo(plan: &[Pending]) -> io::Result<()> {
    plan.iter()
        .try_for_each(|p| write_in_place(&p.file, &p.old))
}

/// Opens a file of `etc`. Never through a link (a link there could lead anywhere), and only a
/// regular file.
fn open(path: &Path, write: bool) -> io::Result<File> {
    let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits().cast_signed();
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(flags)
        .open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ))
    }
}

/// The text of a file, if it is not bigger than the most that is read.
fn read_bounded(file: File) -> io::Result<String> {
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file too big"));
    }
    Ok(text)
}

/// Writes `text` over what the file holds, from its start, and cuts what is left: the file is
/// never empty and keeps its place on the disk, its owner and its permissions.
fn write_in_place(file: &File, text: &str) -> io::Result<()> {
    file.write_all_at(text.as_bytes(), 0)?;
    file.set_len(text.len() as u64)?;
    file.sync_all()
}

/// Keeps a copy in the folder of state, safely on the disk before anything else is done.
fn keep(state: &Path, name: &str, which: &str, text: &str) -> io::Result<()> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(state.join(format!("{name}.{which}")))?;
    // `mode` only counts when the file is made: a copy left by an older run keeps its own.
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all_at(text.as_bytes(), 0)?;
    file.sync_all()
}

mod lock;
mod recover;

use recover::{forget, inode_of};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod confine_tests;

#[cfg(test)]
mod recover_tests;
