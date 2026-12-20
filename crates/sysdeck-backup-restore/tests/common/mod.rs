#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use sysdeck_backup_repo::{
    BackupSpec, FakeRepository, Password, Record, Repository, SnapshotId, SourceRoot, TreePath,
};
use sysdeck_backup_restore::{Dir, Limits, Report, Request, RestoreError, restore};
use sysdeck_testutil::TempDir;

/// A repository with one snapshot of what the records say, and an empty folder to restore into.
pub struct World {
    pub dir: TempDir,
    pub repo: FakeRepository,
    pub id: SnapshotId,
}

pub fn world(records: &[(&str, Record)]) -> World {
    world_with(records, false)
}

/// `unfiltered`: the repository hands over every name, as a layer that forgot to keep the bad ones out would.
pub fn world_with(records: &[(&str, Record)], unfiltered: bool) -> World {
    let mut repo = FakeRepository::init(&Password::new("pw".into()).unwrap());
    if unfiltered {
        repo.let_every_name_through();
    }
    let root = SourceRoot::new("/work/data").unwrap();
    repo.seed_records(&root, records);
    let spec = BackupSpec::new(root).stored_as(SourceRoot::new("/").unwrap());
    let id = repo.backup(&spec).unwrap().id;
    let dir = TempDir::new("restore");
    std::fs::create_dir(dir.path().join("out")).unwrap();
    std::fs::create_dir(dir.path().join("outside")).unwrap();
    World { dir, repo, id }
}

pub fn at(text: &str) -> TreePath {
    TreePath::new(text).unwrap()
}

impl World {
    pub fn out(&self) -> PathBuf {
        self.dir.path().join("out")
    }

    /// What is outside the folder written into: it must stay as it was, empty.
    pub fn outside(&self) -> PathBuf {
        self.dir.path().join("outside")
    }

    pub fn request(&self, path: &str) -> Request {
        let path = at(path);
        let expect = self.repo.node(&self.id, &path).unwrap().id.unwrap();
        Request {
            snapshot: self.id.clone(),
            path,
            expect,
            run: 0xab,
            limits: Limits::default(),
        }
    }

    pub fn restore(&self, path: &str) -> Result<Report, RestoreError> {
        self.restore_with(&self.request(path))
    }

    pub fn restore_with(&self, request: &Request) -> Result<Report, RestoreError> {
        let target = Dir::open(&self.out()).unwrap();
        restore(&self.repo, request, &target, &mut ())
    }
}

/// Every entry under `dir` as `(relative path, kind letter)`, found by walking without following links.
pub fn tree(dir: &std::path::Path) -> Vec<(String, char)> {
    fn walk(base: &std::path::Path, here: &std::path::Path, out: &mut Vec<(String, char)>) {
        for entry in std::fs::read_dir(here).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            let letter = if kind.is_symlink() {
                'l'
            } else if kind.is_dir() {
                'd'
            } else if kind.is_file() {
                'f'
            } else {
                '?'
            };
            out.push((
                path.strip_prefix(base).unwrap().display().to_string(),
                letter,
            ));
            if kind.is_dir() {
                walk(base, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}
