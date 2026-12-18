//! A folder of a test: new, private, and removed when it goes out of scope.

use std::{
    fs,
    os::unix::fs::DirBuilderExt,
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
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        for _ in 0..100 {
            let n = MADE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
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
        let _ = fs::remove_dir_all(&self.path);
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
}
