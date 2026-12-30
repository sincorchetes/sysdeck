//! A folder of a test: new, private, and removed when it goes out of scope.

use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static MADE: AtomicU32 = AtomicU32::new(0);

/// A folder in the system temporary one that did not exist, mode `0700`. The name cannot be
/// guessed and an existing name is never taken over: `create` fails if something is there.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(what: &str) -> Self {
        Self::under(&std::env::temp_dir(), what)
    }

    /// The same in `/tmp` and not in `TMPDIR`, for a folder that holds a socket: the path of a
    /// socket has to be short (108 bytes), and `TMPDIR` can be long (`cargo mutants` sets one).
    pub fn for_sockets(what: &str) -> Self {
        Self::under(Path::new("/tmp"), what)
    }

    fn under(base: &Path, what: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        for _ in 0..100 {
            let n = MADE.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!(
                "sysdeck-{what}-{}-{n}-{:x}",
                std::process::id(),
                nanos.wrapping_mul(n + 1)
            ));
            if fs::DirBuilder::new().mode(0o700).create(&path).is_ok() {
                return Self { path };
            }
        }
        panic!("no new folder could be made for {what}");
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        open_folders(&self.path);
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Gives the owner every right on each folder under `path` (links are not followed), so that what a
/// test shut on purpose, or a process that was killed left shut, can be removed: otherwise it stays
/// in the temporary folder for ever.
fn open_folders(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            open_folders(&entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_folder_is_new_private_and_gone_with_its_owner() {
        let (first, second) = (TempDir::new("t"), TempDir::new("t"));
        assert_ne!(first.path(), second.path());
        let mode = std::os::unix::fs::MetadataExt::mode(&fs::metadata(first.path()).unwrap());
        assert_eq!(mode & 0o777, 0o700);
        let gone = first.path().to_owned();
        drop(first);
        assert!(!gone.exists() && second.path().exists());
    }

    #[test]
    fn a_folder_for_sockets_is_in_tmp_whatever_tmpdir_says() {
        let dir = TempDir::for_sockets("s");
        assert_eq!(dir.path().parent(), Some(Path::new("/tmp")));
        assert!(dir.path().is_dir());
    }

    #[test]
    fn what_was_shut_inside_is_removed_with_the_folder() {
        let dir = TempDir::new("shut");
        let deep = dir.path().join("a/b/c");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("file"), b"x").unwrap();
        for shut in ["a/b/c", "a/b", "a"] {
            fs::set_permissions(dir.path().join(shut), fs::Permissions::from_mode(0o000)).unwrap();
        }
        let gone = dir.path().to_owned();
        drop(dir);
        assert!(
            !gone.exists(),
            "a shut folder is not left in the temporary one"
        );
    }

    #[test]
    fn a_link_is_not_followed_when_the_folders_are_opened() {
        let outside = TempDir::new("outside");
        fs::set_permissions(outside.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let dir = TempDir::new("linked");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        drop(dir);
        let mode = std::os::unix::fs::MetadataExt::mode(&fs::metadata(outside.path()).unwrap());
        assert_eq!(
            mode & 0o777,
            0o500,
            "what the link points to was not touched"
        );
        fs::set_permissions(outside.path(), fs::Permissions::from_mode(0o700)).unwrap();
    }
}
