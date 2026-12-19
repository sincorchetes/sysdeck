//! A real repository in a private temporary folder, removed when it goes out of scope.
#![allow(dead_code)]

use std::{
    fs,
    path::{Path, PathBuf},
};
use sysdeck_backup_repo::{
    BackupSpec, Password, RepoPath, Repository, RusticRepository, SnapshotInfo, SourceRoot,
    contract::Harness,
};
use sysdeck_testutil::TempDir;

pub const PASSWORD: &str = "a long test password, not a real one";

pub fn password() -> Password {
    Password::new(PASSWORD.to_owned()).unwrap()
}

pub struct Real {
    pub dir: TempDir,
    pub repo: RusticRepository,
}

impl Real {
    pub fn new() -> Self {
        let dir = TempDir::new("backup-repo");
        fs::create_dir(dir.path().join("src")).unwrap();
        let repo = RusticRepository::init(&repo_path(dir.path()), &password()).unwrap();
        Self { dir, repo }
    }

    pub fn repo_dir(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    pub fn source_dir(&self) -> PathBuf {
        self.dir.path().join("src")
    }

    pub fn backup(&mut self) -> SnapshotInfo {
        let spec = BackupSpec::new(self.root());
        self.repo.backup(&spec).unwrap()
    }
}

pub fn repo_path(dir: &Path) -> RepoPath {
    RepoPath::new(dir.join("repo").to_str().unwrap()).unwrap()
}

impl Harness for Real {
    type Repo = RusticRepository;

    fn repo(&mut self) -> &mut RusticRepository {
        &mut self.repo
    }

    fn root(&self) -> SourceRoot {
        SourceRoot::new(self.source_dir().to_str().unwrap()).unwrap()
    }

    fn put(&mut self, files: &[(&str, &[u8])]) {
        let src = self.source_dir();
        fs::remove_dir_all(&src).unwrap();
        fs::create_dir(&src).unwrap();
        for (name, data) in files {
            let target = src.join(name);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, data).unwrap();
        }
    }

    fn lose_marker(&mut self) {
        fs::remove_file(self.repo_dir().join("sysdeck-marker")).unwrap();
    }
}

/// Every regular file under `dir`, found by walking.
pub fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_under(&path));
        } else {
            found.push(path);
        }
    }
    found.sort();
    found
}

pub fn keep_one() -> sysdeck_backup_repo::KeepPolicy {
    sysdeck_backup_repo::KeepPolicy::new(1, 0, 0, 0, 0).unwrap()
}

/// Two snapshots that differ.
pub fn two_snapshots(real: &mut Real) {
    for n in 0..2u8 {
        real.put(&[("f", &[n; 4096])]);
        real.backup();
    }
}
