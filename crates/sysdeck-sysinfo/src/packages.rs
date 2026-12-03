//! How many packages are installed, by the package manager of the machine.
//!
//! None of this has a D-Bus source (PackageKit has no count), so each manager's own database is
//! **read, never changed, and only to count**: a plain text file (`dpkg`, `apk`), a folder (`pacman`,
//! `flatpak`) or an SQLite file opened read-only (`nix`, `rpm`). Each one is a documented exception
//! (see AGENTS.md). A manager that is not on the machine is simply not listed, and a database that
//! cannot be read is left out, never an error: the count is a convenience.

use std::path::Path;

mod folders;
mod sqlite;
mod text;

/// Where the count comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    /// The store paths the running system needs (`/run/current-system`).
    NixSystem,
    /// The store paths of the user's profile.
    NixUser,
    Dpkg,
    Pacman,
    Apk,
    Rpm,
    FlatpakSystem,
    FlatpakUser,
}

impl Manager {
    pub fn name(self) -> &'static str {
        match self {
            Self::NixSystem => "nix-system",
            Self::NixUser => "nix-user",
            Self::Dpkg => "dpkg",
            Self::Pacman => "pacman",
            Self::Apk => "apk",
            Self::Rpm => "rpm",
            Self::FlatpakSystem => "flatpak-system",
            Self::FlatpakUser => "flatpak-user",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    pub manager: Manager,
    pub count: usize,
}

/// Every count that can be made on the machine under `root` (`/` on a real one), for the user
/// whose home is `home`.
pub fn count(root: &Path, home: Option<&Path>) -> Vec<Count> {
    let nix_user = home.and_then(|h| sqlite::nix(root, &h.join(".nix-profile")));
    let flatpak_user = home.and_then(|h| folders::flatpak(&h.join(".local/share/flatpak/app")));
    [
        (
            Manager::NixSystem,
            sqlite::nix(root, Path::new("run/current-system")),
        ),
        (Manager::NixUser, nix_user),
        (Manager::Dpkg, text::dpkg(root)),
        (Manager::Pacman, folders::pacman(root)),
        (Manager::Apk, text::apk(root)),
        (Manager::Rpm, sqlite::rpm(root)),
        (
            Manager::FlatpakSystem,
            folders::flatpak(&root.join("var/lib/flatpak/app")),
        ),
        (Manager::FlatpakUser, flatpak_user),
    ]
    .into_iter()
    .filter_map(|(manager, count)| count.map(|count| Count { manager, count }))
    .collect()
}

#[cfg(test)]
mod tests;
