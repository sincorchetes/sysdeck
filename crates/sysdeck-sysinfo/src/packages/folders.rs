//! The package managers that keep a folder per package: `pacman` and `flatpak`.

use std::path::Path;

/// The most entries of a folder looked at.
const MOST: usize = 100_000;

/// How many folders are in `path`, or `None` if it is not a folder.
fn folders_in(path: &Path) -> Option<usize> {
    let entries = std::fs::read_dir(path).ok()?;
    Some(
        entries
            .flatten()
            .take(MOST)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .count(),
    )
}

/// The packages `pacman` has installed: a folder each in its local database.
pub fn pacman(root: &Path) -> Option<usize> {
    folders_in(&root.join("var/lib/pacman/local"))
}

/// The applications of Flatpak in a place: a folder each.
pub fn flatpak(path: &Path) -> Option<usize> {
    folders_in(path)
}
