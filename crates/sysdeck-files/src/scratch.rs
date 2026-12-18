//! A folder of its own for a test: new, private, with a name nobody can guess, taken away when
//! the test is over.

use std::{
    fs,
    path::{Path, PathBuf},
};

use sysdeck_testutil::TempDir;

pub struct Scratch(
    PathBuf,
    /// Removes the folder when it is dropped.
    #[allow(dead_code)]
    TempDir,
);

impl Scratch {
    pub fn new() -> Self {
        let dir = TempDir::new("files");
        Self(dir.path().to_owned(), dir)
    }

    pub fn root(&self) -> &Path {
        &self.0
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A file with `text` in it, and the folders on the way to it.
    pub fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}
