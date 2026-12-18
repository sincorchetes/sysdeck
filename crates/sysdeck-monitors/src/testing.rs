//! A folder of a test: new, private, with a name nobody can guess, removed when it ends.

use std::path::Path;

pub struct TempDir(sysdeck_testutil::TempDir);

impl TempDir {
    pub fn new() -> Self {
        Self(sysdeck_testutil::TempDir::new("monitors"))
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }
}
