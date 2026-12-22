//! What the tests of the round of maintenance share: a repository with a history that the real program
//! is run on, and what it said and left.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::{
    BackupSpec, Password, RepoPath, Repository, RusticRepository, SourceRoot,
};
use sysdeck_testutil::TempDir;

pub const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-maintain");
pub const KEY: &str = "a key for the tests, not a real one";

pub struct World {
    pub dir: TempDir,
    pub repo: RusticRepository,
}

impl World {
    pub fn new(snapshots: u8) -> Self {
        let dir = TempDir::new("maintain-bin");
        let folder = dir.path().join("repo");
        let path = RepoPath::new(folder.to_str().unwrap()).unwrap();
        let mut repo = RusticRepository::init(&path, &Password::new(KEY.into()).unwrap()).unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        for round in 0..snapshots {
            let data: Vec<u8> = (0..60_000u32)
                .map(|i| {
                    (i.wrapping_mul(2_654_435_761)
                        .wrapping_add(u32::from(round) * 977)
                        >> 11) as u8
                })
                .collect();
            fs::write(dir.path().join("src/f"), data).unwrap();
            let root = SourceRoot::new(dir.path().join("src").to_str().unwrap()).unwrap();
            repo.backup(&BackupSpec::new(root)).unwrap();
        }
        fs::write(dir.path().join("repository"), folder.to_str().unwrap()).unwrap();
        fs::write(dir.path().join("key"), KEY).unwrap();
        fs::write(dir.path().join("pin"), repo.pin().id.as_str()).unwrap();
        let record = Confirmation {
            repository: repo.pin().id,
            at: 1,
        };
        fs::write(dir.path().join("recovery"), record.encode()).unwrap();
        Self { dir, repo }
    }

    pub fn at(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    pub fn run(&self, policy: Option<&str>) -> (Option<i32>, String) {
        if let Some(text) = policy {
            fs::write(self.at("policy"), text).unwrap();
        }
        let out = Command::new(BIN)
            .args(["--repository", &self.at("repository")])
            .args(["--key", &self.at("key")])
            .args(["--pin", &self.at("pin")])
            .args(["--recovery", &self.at("recovery")])
            .args(["--policy", &self.at("policy")])
            .args(["--record", &self.at("last")])
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    }

    /// What the round left for the service of the backups, with the time taken out.
    pub fn left(&self) -> String {
        let text = fs::read_to_string(self.at("last")).unwrap();
        let (head, rest) = text.split_once(" how=").unwrap();
        assert!(head.starts_with("maintained at="), "{text}");
        format!("how={}", rest.trim_end())
    }

    /// A few bytes in the middle of the largest pack of data overwritten: a disk that went bad in the data.
    /// The packs of trees are smaller and the structure reads them, and the header of a pack is at its end,
    /// so the structure still says that all is well.
    pub fn spoil_the_data(&self) {
        let mut folders = vec![self.dir.path().join("repo/data")];
        let mut largest = (0, PathBuf::new());
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
                let (path, len) = (entry.path(), entry.metadata().unwrap().len());
                if path.is_dir() {
                    folders.push(path);
                } else if len > largest.0 {
                    largest = (len, path);
                }
            }
        }
        let mut file = fs::OpenOptions::new().write(true).open(&largest.1).unwrap();
        std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(largest.0 / 4)).unwrap();
        std::io::Write::write_all(&mut file, &[0xA5; 64]).unwrap();
    }
}

/// A copy that holds the repository the way a running one does: a shared lock on the file of the runs.
pub fn hold(world: &World) -> fs::File {
    let holder = fs::File::options()
        .create(true)
        .append(true)
        .open(world.dir.path().join("repo/sysdeck-lock"))
        .unwrap();
    holder.lock_shared().unwrap();
    holder
}
