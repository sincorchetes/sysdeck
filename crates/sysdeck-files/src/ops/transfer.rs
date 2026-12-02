//! Renaming, moving and copying entries, never over anything that is already there.

use std::{fs, io, path::Path};

use rustix::fs::{CWD, RenameFlags, renameat_with};

use super::{
    Report, copy,
    names::{ATTEMPTS, candidates, check_name},
    remove,
};

/// Gives `from` the name `to` in the same folder, unless something has that name.
pub(super) fn rename(folder: &Path, from: &str, to: &str) -> io::Result<Report> {
    check_name(from)?;
    check_name(to)?;
    if from != to {
        no_replace(&folder.join(from), &folder.join(to))?;
    }
    Ok(Report {
        done: usize::from(from != to),
        ..Report::default()
    })
}

/// Moves `source` to `destination`, failing with `AlreadyExists` if something is there.
fn no_replace(source: &Path, destination: &Path) -> io::Result<()> {
    renameat_with(CWD, source, CWD, destination, RenameFlags::NOREPLACE).map_err(io::Error::from)
}

/// Puts `name` of folder `from` in folder `to`: a copy, or a move when `cut`. A name that
/// is taken in `to` is turned into `name (2)` and so on.
pub(super) fn paste(from: &Path, to: &Path, name: &str, cut: bool) -> io::Result<()> {
    let source = from.join(name);
    refuse_into_itself(&source, to)?;
    if cut && from == to {
        return Ok(());
    }
    for candidate in candidates(name) {
        match place(&source, &to.join(candidate), cut) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done,
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("there are already {ATTEMPTS} with that name"),
    ))
}

/// Moves `source` to `destination` (and so takes it away from where it was) without
/// replacing anything. Across disks a move is a copy and then the deletion of the original,
/// done only when the whole copy worked.
pub(super) fn relocate(source: &Path, destination: &Path) -> io::Result<()> {
    match no_replace(source, destination) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy::tree(source, destination)?;
            remove(source)
        }
        done => done,
    }
}

fn place(source: &Path, destination: &Path, cut: bool) -> io::Result<()> {
    if cut {
        relocate(source, destination)
    } else {
        copy::tree(source, destination)
    }
}

/// A folder cannot be put inside itself, by a path or through links.
fn refuse_into_itself(source: &Path, to: &Path) -> io::Result<()> {
    if fs::symlink_metadata(source)?.is_dir()
        && fs::canonicalize(to)?.starts_with(fs::canonicalize(source)?)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a folder cannot go into itself",
        ));
    }
    Ok(())
}
