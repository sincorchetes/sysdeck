#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;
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
            .args(["--record", &self.at("last")])
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    }

    /// What the round left for the service of the backups, with the time taken out.
    fn left(&self) -> String {
        let text = fs::read_to_string(self.at("last")).unwrap();
        let (head, rest) = text.split_once(" how=").unwrap();
        assert!(head.starts_with("maintained at="), "{text}");
        format!("how={}", rest.trim_end())
    }

    /// A few bytes in the middle of the largest pack of data overwritten: a disk that went bad in the data.
    /// The packs of trees are smaller and the structure reads them, and the header of a pack is at its end,
    /// so the structure still says that all is well.
    fn spoil_the_data(&self) {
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

#[test]
fn a_round_that_went_well_leaves_it_where_the_service_reads_it() {
    let world = World::new(2);
    let (status, said) = world.run(Some("last=2\ncheck_percent=100\nrestore_files=3\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(
        said.contains("restore: files=1 bytes=60000 failed=0"),
        "{said}"
    );
    assert_eq!(world.left(), "how=well check=ok restore=ok");
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &fs::metadata(world.at("last")).unwrap().permissions(),
    );
    assert_eq!(mode & 0o777, 0o644, "the user of the service reads it");
}

#[test]
fn without_a_restore_test_in_the_policy_it_is_not_run_and_the_record_says_so() {
    let world = World::new(1);
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("restore: not run"), "{said}");
    assert_eq!(world.left(), "how=well check=ok restore=-");
}

#[test]
fn a_repository_whose_data_is_spoiled_fails_the_check_and_the_restore_test_and_says_both() {
    let world = World::new(1);
    world.spoil_the_data();
    let (status, said) = world.run(Some("last=1\ncheck_percent=100\nrestore_files=2\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("restore: files=1 bytes=60000 failed=1"),
        "{said}"
    );
    assert!(!said.contains("check: errors=0"), "{said}");
    assert_eq!(world.left(), "how=attention check=failed restore=failed");
}

#[test]
fn a_repository_whose_structure_fails_is_a_failed_check_and_nothing_else_runs() {
    let world = World::new(1);
    fs::remove_dir_all(world.dir.path().join("repo/index")).unwrap();
    let (status, said) = world.run(Some("last=1\nrestore_files=2\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("retention: stopped by a guard: CheckFailed"),
        "{said}"
    );
    assert!(said.contains("restore: not run"), "{said}");
    assert_eq!(world.left(), "how=attention check=failed restore=-");
}

#[test]
fn a_record_that_cannot_be_written_is_said_and_does_not_change_the_result() {
    let world = World::new(1);
    fs::create_dir(world.at("last")).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("record: not written"), "{said}");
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

#[test]
fn the_record_says_when_the_round_ended() {
    let world = World::new(1);
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(0), "{said}");
    let text = fs::read_to_string(world.at("last")).unwrap();
    let at: u64 = text
        .strip_prefix("maintained at=")
        .and_then(|rest| rest.split(' ').next())
        .unwrap()
        .parse()
        .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(now >= at && now - at < 120, "{at} against {now}");
}

#[test]
fn a_round_that_fails_in_the_middle_is_left_as_interrupted_and_the_disk_is_not_blamed() {
    let world = World::new(1);
    // A list of snapshots to settle that cannot be trusted stops the round with an error, not a verdict.
    fs::write(
        world.dir.path().join("repo/sysdeck-incomplete"),
        "not an id\n",
    )
    .unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("failed: the repository is damaged"),
        "the folder answers, so it is not said to have gone away: {said}"
    );
    assert!(!said.contains("went away"), "{said}");
    assert_eq!(world.left(), "how=interrupted check=- restore=-");
}
