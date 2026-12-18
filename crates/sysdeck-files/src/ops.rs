//! What can be done to files: make, rename, copy, move, send to the trash and delete.
//!
//! Part of the documented exception for the Files panel (see `fs`): it runs as the user of
//! the TUI with no privilege, spawns no process and has no `unsafe` of ours. Nothing is
//! ever overwritten (a name that is taken gets another), links are copied as links and
//! never followed, and what is asked is bounded before anything is done.

use std::{
    io,
    path::{Path, PathBuf},
};

mod copy;
mod names;
mod pinned;
mod restore;
mod transfer;
mod trash;

pub use names::{NameProblem, check_name};
use pinned::Anchor;
pub use pinned::{Pin, Pinned};
pub(crate) use restore::origin;
pub use trash::Places;

/// Most entries one operation names, so a flood of marks cannot become a flood of work.
pub const MAX_TARGETS: usize = 1000;
/// Most failures told by name; the rest are only counted.
const MAX_TOLD: usize = 3;

/// What the panel asks to be done. Names are those of entries of one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Create {
        folder: PathBuf,
        name: String,
        is_folder: bool,
    },
    Rename {
        folder: PathBuf,
        from: String,
        to: String,
    },
    Paste {
        from: PathBuf,
        to: PathBuf,
        names: Vec<String>,
        cut: bool,
    },
    /// What the user chose to send to the trash, as it was when it was listed.
    Trash {
        folder: PathBuf,
        targets: Vec<Pinned>,
    },
    /// What the user confirmed to delete for good, as it was when it was listed.
    Remove {
        folder: PathBuf,
        targets: Vec<Pinned>,
    },
    /// Puts things of the trash back where they were.
    Restore { names: Vec<String> },
    /// Deletes everything in the trash for good.
    Empty,
}

/// How an operation went: what was done, and what was not and why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub done: usize,
    pub failed: usize,
    /// The first failures, as `name: reason`.
    pub told: Vec<String>,
}

impl Report {
    fn succeeded(&mut self) {
        self.done += 1;
    }

    fn failure(&mut self, name: &str, error: &io::Error) {
        self.failed += 1;
        if self.told.len() < MAX_TOLD {
            self.told.push(format!("{name}: {error}"));
        }
    }
}

/// Does `operation`. A failure that stops everything is the `Err`; one that stops only one
/// of the names is told in the report.
pub fn run(places: &Places, operation: &Operation) -> Result<Report, String> {
    match operation {
        Operation::Create {
            folder,
            name,
            is_folder,
        } => create(folder, name, *is_folder),
        Operation::Rename { folder, from, to } => transfer::rename(folder, from, to),
        Operation::Paste {
            from,
            to,
            names,
            cut,
        } => each(names, |name| transfer::paste(from, to, name, *cut)),
        Operation::Trash { folder, targets } => each_pinned(targets, |chosen| {
            let path = target(places, folder, &chosen.name)?;
            Anchor::open(folder)?.check(&chosen.name, chosen.pin)?;
            trash::send(places, &path)
        }),
        Operation::Remove { folder, targets } => each_pinned(targets, |chosen| {
            target(places, folder, &chosen.name)?;
            Anchor::open(folder)?.remove(&chosen.name, chosen.pin)?;
            if *folder == places.files() {
                restore::forget(places, &chosen.name);
            }
            Ok(())
        }),
        Operation::Restore { names } => each(names, |name| restore::restore(places, name)),
        Operation::Empty => restore::empty(places),
    }
    .map_err(|e| e.to_string())
}

/// Applies `action` to each name, collecting what failed.
fn each(names: &[String], mut action: impl FnMut(&str) -> io::Result<()>) -> io::Result<Report> {
    each_of(names, String::as_str, |name| action(name))
}

/// The same for what was pinned.
fn each_pinned(
    targets: &[Pinned],
    action: impl FnMut(&Pinned) -> io::Result<()>,
) -> io::Result<Report> {
    each_of(targets, |chosen| chosen.name.as_str(), action)
}

fn each_of<T>(
    items: &[T],
    name_of: impl Fn(&T) -> &str,
    mut action: impl FnMut(&T) -> io::Result<()>,
) -> io::Result<Report> {
    if items.len() > MAX_TARGETS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many entries",
        ));
    }
    let mut report = Report::default();
    for item in items {
        let name = name_of(item);
        match check_name(name)
            .map_err(io::Error::from)
            .and_then(|()| action(item))
        {
            Ok(()) => report.succeeded(),
            Err(error) => report.failure(name, &error),
        }
    }
    Ok(report)
}

fn create(folder: &Path, name: &str, is_folder: bool) -> io::Result<Report> {
    check_name(name)?;
    let path = folder.join(name);
    if is_folder {
        std::fs::DirBuilder::new().create(&path)?;
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
    }
    Ok(Report {
        done: 1,
        ..Report::default()
    })
}

/// The path of `name` in `folder`, if it is something that may be taken away: the home
/// folder and what holds it are not.
fn target(places: &Places, folder: &Path, name: &str) -> io::Result<PathBuf> {
    let path = folder.join(name);
    if places.protects(&path) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "your home folder, and what holds it, stay",
        ));
    }
    Ok(path)
}

/// Deletes for good: a link is deleted, never what it leads to.
fn remove(path: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod transfer_tests;
