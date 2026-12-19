#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::process::Command;

use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::{
    BackupSpec, Password, RepoPath, Repository, RusticRepository, SourceRoot,
};
use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-maintain");
const KEY: &str = "a key for the tests, not a real one";

struct World {
    dir: TempDir,
    repo: RusticRepository,
}

impl World {
    fn new(snapshots: u8) -> Self {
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

    fn at(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    fn run(&self, policy: Option<&str>) -> (Option<i32>, String) {
        if let Some(text) = policy {
            fs::write(self.at("policy"), text).unwrap();
        }
        let out = Command::new(BIN)
            .args(["--repository", &self.at("repository")])
            .args(["--key", &self.at("key")])
            .args(["--pin", &self.at("pin")])
            .args(["--recovery", &self.at("recovery")])
            .args(["--policy", &self.at("policy")])
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    }
}

#[test]
fn a_round_forgets_prunes_checks_and_says_only_counts() {
    let world = World::new(3);
    let (status, said) = world.run(Some("last=1\ncheck_percent=100\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(
        said.contains("incomplete: forgotten=0 gone=0 kept=0"),
        "{said}"
    );
    assert!(said.contains("retention: forgotten=2"), "{said}");
    assert!(said.contains("prune: packs="), "{said}");
    assert!(said.contains("check: errors=0 warnings=0"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 1);
    assert!(
        !said.contains(world.dir.path().to_str().unwrap()),
        "no path of ours or the system's: {said}"
    );
}

#[test]
fn with_no_policy_file_nothing_is_forgotten() {
    let world = World::new(2);
    let (status, said) = world.run(None);
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("retention: not run"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn a_repository_that_a_copy_holds_ends_with_the_code_that_says_try_later() {
    let world = World::new(2);
    let holder = fs::File::options()
        .create(true)
        .append(true)
        .open(world.dir.path().join("repo/sysdeck-lock"))
        .unwrap();
    holder.lock_shared().unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(75), "{said}");
    assert_eq!(
        world.repo.snapshots().unwrap().len(),
        2,
        "nothing was forgotten"
    );
    drop(holder);
    assert_eq!(world.run(Some("last=1\n")).0, Some(0));
}

#[test]
fn a_policy_that_is_wrong_or_a_repository_that_is_not_the_pinned_one_stops_everything() {
    let world = World::new(2);
    let (status, said) = world.run(Some("last=banana\n"));
    assert_eq!(
        (status, said.as_str()),
        (Some(2), "the policy is wrong: nothing was done\n")
    );
    fs::write(world.at("pin"), "2".repeat(64)).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("not the pinned repository"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
    fs::remove_file(world.at("pin")).unwrap();
    assert_eq!(
        world.run(Some("last=1\n")).0,
        Some(1),
        "no pin, no maintenance"
    );
}

#[test]
fn a_guard_that_stops_it_is_for_somebody_to_look_at() {
    let world = World::new(2);
    fs::remove_file(world.dir.path().join("repo/sysdeck-marker")).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("stopped by a guard"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn a_bad_option_is_an_error_of_the_program() {
    let out = Command::new(BIN).arg("--bogus").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(BIN).arg("--policy").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn without_a_confirmed_recovery_key_the_round_does_nothing() {
    let world = World::new(2);
    fs::remove_file(world.at("recovery")).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("Recovery"), "{said}");
    assert_eq!(
        world.repo.snapshots().unwrap().len(),
        2,
        "nothing was forgotten"
    );
    let other = Confirmation {
        repository: sysdeck_backup_repo::RepoId::new(&"3".repeat(64)).unwrap(),
        at: 1,
    };
    fs::write(world.at("recovery"), other.encode()).unwrap();
    assert_eq!(
        world.run(Some("last=1\n")).0,
        Some(1),
        "the confirmation of another repository"
    );
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
}
