//! Whether a text names a package file that this machine can be asked to install. PackageKit
//! reads the file as root, so it has to be one that nobody else can swap between being shown and
//! being installed: the user's or root's, and not writable by everyone.

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use sysdeck_packagekit::Daemon;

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

/// The full path of what was typed, `~/` being the home folder.
pub fn check(typed: &str, home: Option<&Path>, daemon: &Daemon) -> Result<String, Problem> {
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
    let found = fs::metadata(&path).map_err(|_| Problem::Missing)?;
    if !found.is_file() {
        return Err(Problem::Missing);
    }
    let owner = found.uid() == 0 || Some(found.uid()) == me();
    if !owner || found.mode() & 0o002 != 0 {
        return Err(Problem::Unsafe);
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::daemon;

    #[test]
    fn only_a_package_of_this_system_that_nobody_else_can_change() {
        let home = std::env::temp_dir().join(format!("sysdeck-file-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let file = home.join("a.deb");
        fs::write(&file, "x").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
        let mut apt = daemon("ubuntu;24.04;x86_64");
        apt.backend = "apt".into();
        let ask = |typed: &str| check(typed, Some(&home), &apt);
        assert_eq!(ask("~/a.deb"), Ok(file.to_str().unwrap().to_owned()));
        assert_eq!(ask("a.deb"), Err(Problem::Path));
        assert_eq!(ask("~/a.rpm"), Err(Problem::Kind));
        assert_eq!(ask("~/b.deb"), Err(Problem::Missing));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(ask("~/a.deb"), Err(Problem::Unsafe));
        fs::remove_dir_all(&home).unwrap();
    }
}
