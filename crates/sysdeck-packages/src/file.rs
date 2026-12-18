//! Whether a text names a package file that this machine can be asked to install. PackageKit
//! reads the file as root, so it has to be one that nobody else can swap between being shown and
//! being installed: a regular file of the user's or root's, not writable by everyone, in folders
//! that only the user and root can write (a folder that its group can write counts only when the
//! group is the private group of its owner). Whatever passes is pinned (`pin`).

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use rust_i18n::t;
use sysdeck_packagekit::Daemon;

mod pin;

pub use pin::{Pin, Trust};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Not a full path.
    Path,
    /// Not a package of this system.
    Kind,
    /// Not there, or not a file.
    Missing,
    /// Somebody else could change it.
    Unsafe,
    /// It is not what it was when it was shown.
    Changed,
}

/// The endings of the package files of a backend.
fn endings(daemon: &Daemon) -> &'static [&'static str] {
    match daemon.backend.as_str() {
        "apt" | "aptcc" => &[".deb"],
        "dnf" | "dnf5" | "yum" | "zypp" => &[".rpm"],
        "alpm" => &[".pkg.tar.zst", ".pkg.tar.xz"],
        // The backend of the tests.
        "dummy" => &[".rpm"],
        _ => &[],
    }
}

/// The user this program runs as: who owns its own entry in `/proc`.
fn me() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// The full path of what was typed, `~/` being the home folder, and the file pinned. A link is
/// refused, and so is a file in a folder that others can write.
pub fn check(
    typed: &str,
    home: Option<&Path>,
    daemon: &Daemon,
    trust: &Trust,
) -> Result<(String, Pin), Problem> {
    let typed = typed.trim();
    let path = match (typed.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(typed),
    };
    if !path.is_absolute() {
        return Err(Problem::Path);
    }
    let text = path.to_str().ok_or(Problem::Path)?;
    if !endings(daemon).iter().any(|end| text.ends_with(end)) {
        return Err(Problem::Kind);
    }
    let found = fs::symlink_metadata(&path).map_err(|_| Problem::Missing)?;
    if found.is_symlink() {
        return Err(Problem::Unsafe);
    }
    // A folder on the way that is a link (`/home` on some systems) is followed once, here: what
    // is then examined and pinned is the real path.
    let real = fs::canonicalize(&path).map_err(|_| Problem::Missing)?;
    let pin = Pin::take(&real, trust)?;
    let text = real.to_str().ok_or(Problem::Path)?.to_owned();
    Ok((text, pin))
}

/// Fails unless the file is still what the user was shown. It is called right before
/// PackageKit is asked to read the path, which is as late as this program can look.
pub async fn still_the_same(path: &str, pin: &Pin) -> Result<(), sysdeck_packagekit::Error> {
    let (path, pin) = (PathBuf::from(path), pin.clone());
    let refused = |problem: Problem| {
        let said = match problem {
            Problem::Changed => t!("file_changed"),
            Problem::Missing => t!("file_missing"),
            _ => t!("file_unsafe"),
        };
        sysdeck_packagekit::Error::Failed(said.into_owned())
    };
    match tokio::task::spawn_blocking(move || pin.verify(&path)).await {
        Ok(checked) => checked.map_err(refused),
        Err(_) => Err(refused(Problem::Changed)),
    }
}

#[cfg(test)]
mod tests;
