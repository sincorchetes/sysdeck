//! A folder of our own for the tests that need files, removed when the test ends.

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use crate::catalog::Trust;

pub struct Scratch {
    root: PathBuf,
}

impl Scratch {
    pub fn new(label: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-entry-{}-{}-{label}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The user who owns everything made here: the one running the test.
    pub fn uid(&self) -> u32 {
        fs::metadata(&self.root).unwrap().uid()
    }

    /// What trusts this folder and the user running the test, as a real machine trusts `root`.
    pub fn trust(&self) -> Trust {
        Trust::new(self.uid(), &self.root)
    }

    /// A folder, with exactly this mode whatever the `umask` is.
    pub fn dir(&self, name: &str, mode: u32) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    /// A file, with exactly this mode.
    pub fn file(&self, name: &str, content: &str, mode: u32) -> PathBuf {
        let path = self.root.join(name);
        fs::write(&path, content).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A folder a test left unreadable would stop the removal.
        let _ = fs::remove_dir_all(&self.root);
    }
}
