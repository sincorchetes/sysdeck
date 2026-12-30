//! Renaming, moving and copying entries, never over anything that is already there.

use std::{fs, io, path::Path};

use rustix::fs::{CWD, RenameFlags, renameat_with};

use super::{
    Anchor, Pin, Report, copy,
    names::{ATTEMPTS, candidates, check_name},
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
///
/// The copy can take minutes, and in a folder that others can write to another entry can be
/// given the name of the original meanwhile; so the original is pinned before the copy and
/// deleted through the descriptor of its folder only if it is still the pinned one (finding
/// A-57 of the audit of 2026-12-29). If it is not, the copy stays and so does what has the name.
pub(super) fn relocate(source: &Path, destination: &Path) -> io::Result<()> {
    match no_replace(source, destination) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            let pin = Pin::of(&fs::symlink_metadata(source)?);
            copy::tree(source, destination)?;
            remove_pinned(source, pin).map_err(|_| kept())
        }
        done => done,
    }
}

/// Takes `path` away if it is still what `pin` says.
fn remove_pinned(path: &Path, pin: Pin) -> io::Result<()> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
    else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    Anchor::open(folder)?.remove(name, Some(pin))
}

fn kept() -> io::Error {
    io::Error::other("it was copied, but the original changed meanwhile and was kept")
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    fn pin_of(path: &Path) -> Pin {
        Pin::of(&fs::symlink_metadata(path).unwrap())
    }

    #[test]
    fn the_original_of_a_move_across_disks_goes_only_if_it_is_still_the_pinned_one() {
        let scratch = Scratch::new();
        scratch.file("shared/data/big", "copied");
        scratch.file("shared/thesis/chapter", "precious");
        let data = scratch.path("shared/data");
        let pin = pin_of(&data);
        // While the copy runs, another puts a tree of the user's under the name.
        fs::rename(&data, scratch.path("shared/elsewhere")).unwrap();
        fs::rename(scratch.path("shared/thesis"), &data).unwrap();
        assert!(remove_pinned(&data, pin).is_err());
        assert!(scratch.path("shared/data/chapter").exists(), "it stays");

        let pin = pin_of(&scratch.path("shared/elsewhere"));
        remove_pinned(&scratch.path("shared/elsewhere"), pin).unwrap();
        assert!(!scratch.path("shared/elsewhere").exists());
    }
}
