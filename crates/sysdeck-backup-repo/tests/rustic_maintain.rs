//! Prune: what a forget leaves and what a copy that was cut leaves, taken with the repository held
//! alone and under the guards of retention.

mod common;

use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use common::{Real, files_under, password, repo_path};
use sysdeck_backup_repo::{
    BackupSpec, CheckScope, Pruned, RepoError, Repository, RusticRepository, Skip, SnapshotId,
    TreePath, contract::Harness,
};

/// Content that does not compress and that no other file shares, so that each snapshot has data of
/// its own.
fn random(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed * 2 + 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

fn three_different(real: &mut Real) -> Vec<SnapshotId> {
    let mut ids = Vec::new();
    for seed in 1..=3u64 {
        real.put(&[("f", &random(seed, 200_000))]);
        ids.push(real.backup().id);
    }
    ids
}

#[test]
fn a_forget_leaves_data_that_a_prune_takes_and_what_is_kept_is_whole() {
    let mut real = Real::new();
    let ids = three_different(&mut real);
    let pin = real.repo.pin();
    real.repo.forget(&ids[1], &pin).unwrap();
    assert!(
        real.repo.check(CheckScope::Structure).unwrap().is_clean(),
        "a forget leaves the data"
    );
    let Pruned::Done(summary) = real.repo.prune(&pin).unwrap() else {
        panic!("the guards should pass");
    };
    assert!(
        summary.packs_removed > 0 && summary.bytes_removed > 150_000,
        "{summary:?}"
    );
    assert!(
        real.repo
            .check(CheckScope::ReadData(100))
            .unwrap()
            .is_clean()
    );
    let left = real.repo.snapshots().unwrap();
    assert_eq!(left.len(), 2);
    for snapshot in &left {
        let file = TreePath::root().join(&snapshot.paths[0][1..]).ok();
        assert!(
            real.repo.list_dir(&snapshot.id, &TreePath::root()).is_ok(),
            "{file:?}"
        );
    }
    assert_eq!(
        real.repo.prune(&pin).unwrap(),
        Pruned::Done(Default::default()),
        "a second prune has nothing to do"
    );
}

#[test]
fn a_prune_stops_at_every_guard_of_retention_and_deletes_nothing() {
    let mut real = Real::new();
    let ids = three_different(&mut real);
    let pin = real.repo.pin();
    real.repo.forget(&ids[0], &pin).unwrap();
    let before = files_under(&real.repo_dir().join("data")).len();

    let other = sysdeck_backup_repo::RepoPin {
        id: sysdeck_backup_repo::RepoId::new(&"2".repeat(64)).unwrap(),
        device: pin.device,
    };
    assert_eq!(
        real.repo.prune(&other).unwrap(),
        Pruned::Skipped(Skip::WrongRepository)
    );

    fs::create_dir_all(real.repo_dir().join("locks")).unwrap();
    fs::write(real.repo_dir().join("locks").join("abc"), b"{}").unwrap();
    assert_eq!(
        real.repo.prune(&pin).unwrap(),
        Pruned::Skipped(Skip::Locked)
    );
    fs::remove_file(real.repo_dir().join("locks").join("abc")).unwrap();

    let held = fs::File::options()
        .create(true)
        .append(true)
        .open(real.repo_dir().join("sysdeck-lock"))
        .unwrap();
    held.lock_shared().unwrap();
    assert_eq!(real.repo.prune(&pin), Err(RepoError::Busy));
    drop(held);

    for index in files_under(&real.repo_dir().join("index")) {
        fs::remove_file(index).unwrap();
    }
    assert_eq!(
        real.repo.prune(&pin).unwrap(),
        Pruned::Skipped(Skip::CheckFailed)
    );

    let marker = real.repo_dir().join("sysdeck-marker");
    let text = fs::read(&marker).unwrap();
    fs::remove_file(&marker).unwrap();
    assert_eq!(
        real.repo.prune(&pin).unwrap(),
        Pruned::Skipped(Skip::MarkerMissing)
    );
    fs::write(&marker, text).unwrap();

    assert_eq!(
        files_under(&real.repo_dir().join("data")).len(),
        before,
        "nothing was deleted"
    );
}

#[test]
fn what_a_cut_backup_leaves_is_taken_by_a_prune() {
    let mut real = Real::new();
    real.put(&[("f", &random(9, 100_000))]);
    real.backup();
    let src = real.source_dir();
    for n in 0..8u64 {
        fs::write(src.join(format!("big{n}")), random(100 + n, 3_000_000)).unwrap();
    }
    let data = real.repo_dir().join("data");
    let whole = files_under(&data).len();
    let mut cut = false;
    for _ in 0..3 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "backup_child", "--nocapture", "--test-threads=1"])
            .env("SYSDECK_TEST_BACKUP", real.repo_dir())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let said = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok)
            .any(|l| l.ends_with("backing up"));
        assert!(said, "the child did not start");
        // The moment it has written a pack and no index: the middle of a copy.
        let mut waited = 0;
        while files_under(&data).len() == whole && waited < 20_000 {
            thread::sleep(Duration::from_millis(2));
            waited += 2;
        }
        child.kill().ok();
        child.wait().unwrap();
        cut = real.repo.snapshots().unwrap().len() == 1 && files_under(&data).len() > whole;
        if cut {
            break;
        }
        // It ended before the kill: start again from a repository that has only the first one.
        let pin = real.repo.pin();
        for snapshot in real.repo.snapshots().unwrap().iter().skip(1) {
            real.repo.forget(&snapshot.id, &pin).unwrap();
        }
        real.repo.prune(&pin).unwrap();
    }
    assert!(
        cut,
        "a copy cut in the middle should leave packs that nothing uses"
    );
    let pin = real.repo.pin();
    let Pruned::Done(summary) = real.repo.prune(&pin).unwrap() else {
        panic!("the guards should pass");
    };
    assert!(summary.packs_removed > 0, "{summary:?}");
    assert!(
        summary.bytes_removed > 1_000_000,
        "the cut pack is counted: {summary:?}"
    );
    assert_eq!(
        files_under(&data).len(),
        whole,
        "the packs of the cut copy are gone"
    );
    let after = real.repo.check(CheckScope::ReadData(100)).unwrap();
    assert!(after.is_clean() && after.warnings == 0, "{after:?}");
    assert_eq!(
        real.repo.snapshots().unwrap().len(),
        1,
        "the snapshot that was whole is kept"
    );
}

#[test]
fn backup_child() {
    let Some(path) = std::env::var_os("SYSDECK_TEST_BACKUP") else {
        return;
    };
    let dir = Path::new(&path).parent().unwrap();
    let mut repo = RusticRepository::open(&repo_path(dir), &password()).unwrap();
    let root = sysdeck_backup_repo::SourceRoot::new(dir.join("src").to_str().unwrap()).unwrap();
    println!("backing up");
    let _ = repo.backup(&BackupSpec::new(root));
}

#[test]
fn a_repository_with_no_snapshots_has_a_plan_that_forgets_nothing() {
    let real = Real::new();
    let pin = real.repo.pin();
    let planned = real.repo.plan_retention(&common::keep_one(), &pin).unwrap();
    let sysdeck_backup_repo::Planned::Ready(plan) = planned else {
        panic!("an empty repository is not 'would forget all': {planned:?}");
    };
    assert!(plan.forget().is_empty());
}
