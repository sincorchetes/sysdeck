//! Whether CUPS is on this machine at all, told apart from "it is not running" by what is on
//! disk: the socket of cupsd, or its binary in the usual places. Read-only metadata checks:
//! nothing is opened, started or spawned.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use sysdeck_ipp::CUPS_SOCKET;

/// Where the packages of the distributions put `cupsd`.
const DIRS: [&str; 9] = [
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/usr/local/sbin",
    "/usr/lib/cups/daemon",
    "/usr/libexec/cups",
    "/usr/lib/cups",
    "/run/current-system/sw/sbin",
    "/run/current-system/sw/bin",
];

pub struct Presence {
    socket: PathBuf,
    dirs: Vec<PathBuf>,
}

impl Presence {
    /// The socket of cupsd, and the usual places plus the `PATH`.
    pub fn standard() -> Self {
        let path = env::var_os("PATH").unwrap_or_default();
        let dirs = DIRS
            .iter()
            .map(PathBuf::from)
            .chain(env::split_paths(&path))
            .collect();
        Self::new(CUPS_SOCKET.into(), dirs)
    }

    pub fn new(socket: PathBuf, dirs: Vec<PathBuf>) -> Self {
        Self { socket, dirs }
    }

    /// Whether the socket is there or a `cupsd` is in one of the places.
    pub fn installed(&self) -> bool {
        fs::symlink_metadata(&self.socket).is_ok() || self.dirs.iter().any(|dir| has_cupsd(dir))
    }
}

fn has_cupsd(dir: &Path) -> bool {
    fs::metadata(dir.join("cupsd")).is_ok_and(|found| found.is_file())
}

#[cfg(test)]
mod tests;
