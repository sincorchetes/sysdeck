//! The world of the tests of the class that restores: a fake repository, a folder of its own and who it is for.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use sysdeck_backup_capture::{People, RepoRestorer};
use sysdeck_backup_repo::{
    BackupSpec, FakeRepository, Password, Record, Repository, SnapshotId, SourceRoot, TreePath,
};
use sysdeck_backup_restore::Limits;
use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::RestoreRequest;
use sysdeck_testutil::TempDir;

pub struct World {
    pub dir: TempDir,
    pub restorer: RepoRestorer<FakeRepository>,
    pub snapshot: SnapshotId,
    pub id: String,
    pub uid: u32,
    pub gid: u32,
}

/// Only this user can be given anything, which is what a test can do without the capability.
pub fn people(uid: u32, gid: u32) -> People {
    People {
        uids: uid..uid + 1,
        gids: gid..gid + 1,
        except: Vec::new(),
    }
}

pub fn world(limits: Option<Limits>) -> World {
    let dir = TempDir::new("restorer");
    let root = dir.path().join("restore");
    fs::create_dir(&root).unwrap();
    let mut repo = FakeRepository::init(&Password::new("pw".into()).unwrap());
    let source = SourceRoot::new("/work/data").unwrap();
    repo.seed_records(
        &source,
        &[
            ("top/a.txt", Record::file(b"hello").mode(0o4755)),
            ("top/sub/b.txt", Record::file(b"bee")),
            ("top/l", Record::symlink("a.txt")),
            ("top/out", Record::symlink("/etc/shadow")),
        ],
    );
    let snapshot = repo
        .backup(&BackupSpec::new(source).stored_as(SourceRoot::new("/").unwrap()))
        .unwrap()
        .id;
    let id = repo
        .node(&snapshot, &TreePath::new("top").unwrap())
        .unwrap()
        .id
        .unwrap();
    let pinned = repo.pin().id;
    let me = fs::metadata(dir.path()).unwrap();
    let mut restorer = RepoRestorer::new(repo, pinned, &root, people(me.uid(), me.gid()));
    if let Some(limits) = limits {
        restorer = restorer.with_limits(limits);
    }
    World {
        dir,
        restorer,
        snapshot,
        id: id.as_str().to_owned(),
        uid: me.uid(),
        gid: me.gid(),
    }
}

impl World {
    pub fn root(&self) -> PathBuf {
        self.dir.path().join("restore")
    }

    pub fn request(&self, run: u64) -> RestoreRequest {
        RestoreRequest {
            run: RunId::new(run),
            snapshot: self.snapshot.as_str().to_owned(),
            id: self.id.clone(),
            uid: self.uid,
            gid: self.gid,
            path: "/top".to_owned(),
        }
    }

    pub fn left(&self) -> Vec<String> {
        fn walk(base: &std::path::Path, at: &std::path::Path, out: &mut Vec<String>) {
            let Ok(entries) = fs::read_dir(at) else {
                return;
            };
            for entry in entries {
                let path = entry.unwrap().path();
                out.push(path.strip_prefix(base).unwrap().display().to_string());
                if fs::symlink_metadata(&path).unwrap().is_dir() {
                    walk(base, &path, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root(), &self.root(), &mut out);
        out.sort();
        out
    }
}
