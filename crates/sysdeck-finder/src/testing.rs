//! What the tests of the panel share: an index on disk, and a scanner that is not systemd.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::future::BoxFuture;
use sysdeck_finder_index::{Entry, Index, Kind, Plan, write_atomic};
use sysdeck_testutil::TempDir;

use crate::job::Scanner;

/// A home and a folder for the index, in a folder that goes when the test ends.
pub struct Place {
    pub dir: TempDir,
    pub plan: Plan,
}

impl Place {
    pub fn new() -> Self {
        let dir = TempDir::new("finder-panel");
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let plan = Plan {
            home,
            folder: base.join("state").join("sysdeck").join("finder"),
        };
        Self { dir, plan }
    }

    /// Writes an index of these paths (a path that ends in `/` is a folder).
    pub fn write(&self, paths: &[&str]) {
        write_atomic(&self.plan.folder, &index(paths)).unwrap();
    }

    pub fn file(&self, relative: &str) -> PathBuf {
        let path = self.plan.home.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "x").unwrap();
        path
    }
}

pub fn index(paths: &[&str]) -> Index {
    Index {
        scanned_at: 1_000,
        partial: false,
        skipped: 0,
        entries: paths
            .iter()
            .map(|path| match path.strip_suffix('/') {
                Some(folder) => Entry {
                    kind: Kind::Directory,
                    path: folder.to_owned(),
                },
                None => Entry {
                    kind: Kind::File,
                    path: (*path).to_owned(),
                },
            })
            .collect(),
    }
}

/// A scanner that counts how many times it was started, answers what it is told to, and can do
/// something when it starts (make the index of the pass that "ran").
pub struct FakeScanner {
    pub started: AtomicUsize,
    answer: Result<(), String>,
    on_start: Box<dyn Fn() + Send + Sync>,
}

impl FakeScanner {
    pub fn ok() -> Arc<Self> {
        Self::doing(|| {})
    }

    pub fn failing(error: &str) -> Arc<Self> {
        Arc::new(Self {
            started: AtomicUsize::new(0),
            answer: Err(error.to_owned()),
            on_start: Box::new(|| {}),
        })
    }

    pub fn doing(on_start: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            started: AtomicUsize::new(0),
            answer: Ok(()),
            on_start: Box::new(on_start),
        })
    }

    pub fn times(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }
}

impl Scanner for FakeScanner {
    fn start(&self) -> BoxFuture<'_, Result<(), String>> {
        self.started.fetch_add(1, Ordering::SeqCst);
        (self.on_start)();
        let answer = self.answer.clone();
        Box::pin(async move { answer })
    }
}
