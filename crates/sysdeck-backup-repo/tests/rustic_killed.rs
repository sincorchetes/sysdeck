//! Runs of the repository that die: a process that holds the lock and is killed, and a prune that
//! is killed in the middle. They start the test binary again as a child (the tests with `_child`
//! in their name do something only when the parent asks for it with an environment variable).

mod common;

use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

use common::{Real, keep_one, password, repo_path, two_snapshots};
use sysdeck_backup_repo::{
    BackupSpec, CheckScope, Planned, RepoError, Repository, Retention, RusticRepository, Skip,
    TreePath, contract::Harness,
};

/// A process that holds the lock, and is killed: the lock is gone with it.
fn holder(path: &Path, shared: bool) -> Child {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "holder_child", "--nocapture", "--test-threads=1"])
        .env("SYSDECK_TEST_HOLD", path)
        .env("SYSDECK_TEST_SHARED", if shared { "1" } else { "0" })
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = child.stdout.take().unwrap();
    let said_held = BufReader::new(out)
        .lines()
        .map_while(Result::ok)
        // libtest writes "test holder_child ... " before the output of a test it does not capture.
        .any(|l| l.ends_with("held"));
    assert!(said_held, "the child did not take the lock");
    child
}

#[test]
fn holder_child() {
    let Some(path) = std::env::var_os("SYSDECK_TEST_HOLD") else {
        return;
    };
    let file = fs::File::options()
        .create(true)
        .append(true)
        .open(Path::new(&path).join("sysdeck-lock"))
        .unwrap();
    if std::env::var("SYSDECK_TEST_SHARED").is_ok_and(|v| v == "1") {
        file.lock_shared().unwrap();
    } else {
        file.lock().unwrap();
    }
    println!("held");
    thread::sleep(Duration::from_secs(120));
}

#[test]
fn a_run_that_is_killed_leaves_no_lock_that_nobody_can_take_back() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let spec = BackupSpec::new(real.root());
    let mut child = holder(&real.repo_dir(), false);
    assert_eq!(
        real.repo.backup(&spec).unwrap_err(),
        RepoError::Busy,
        "while it lives"
    );
    child.kill().unwrap();
    child.wait().unwrap();
    real.repo.backup(&spec).unwrap();
    let pin = real.repo.pin();
    assert!(matches!(
        real.repo.plan_retention(&keep_one(), &pin).unwrap(),
        Planned::Ready(_)
    ));
}

#[test]
fn a_backup_that_is_running_in_another_process_stops_the_prune_until_it_is_gone() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    let Planned::Ready(plan) = real.repo.plan_retention(&keep_one(), &pin).unwrap() else {
        panic!("the guards should pass");
    };
    let mut child = holder(&real.repo_dir(), true);
    assert_eq!(
        real.repo.apply_retention(&plan).unwrap(),
        Retention::Skipped(Skip::Locked)
    );
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(matches!(
        real.repo.apply_retention(&plan).unwrap(),
        Retention::Applied { .. }
    ));
}

fn big_repo() -> Real {
    let mut real = Real::new();
    for round in 0..8u64 {
        let src = real.source_dir();
        for n in 0..6u64 {
            let mut state = (round * 100 + n) | 1;
            let data: Vec<u8> = (0..300_000)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state >> 24) as u8
                })
                .collect();
            fs::write(src.join(format!("f{n}")), data).unwrap();
        }
        real.backup();
    }
    real
}

#[test]
fn prune_child() {
    let Some(path) = std::env::var_os("SYSDECK_TEST_PRUNE") else {
        return;
    };
    let path = repo_path(Path::new(&path).parent().unwrap());
    let mut repo = RusticRepository::open(&path, &password()).unwrap();
    let pin = repo.pin();
    if let Planned::Ready(plan) = repo.plan_retention(&keep_one(), &pin).unwrap() {
        println!("applying");
        repo.apply_retention(&plan).unwrap();
    }
    println!("done");
}

/// A prune that is killed at several moments: the snapshot that was to be kept is whole, nothing
/// holds the repository, and the next retention run and a full check leave it clean.
#[test]
fn a_prune_that_is_killed_leaves_a_repository_that_the_next_run_puts_right() {
    // Milliseconds after the child says that it is applying: the kill lands inside the prune.
    for delay in [0_u64, 5, 20, 60, 150, 400] {
        let mut real = big_repo();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "prune_child", "--nocapture", "--test-threads=1"])
            .env("SYSDECK_TEST_PRUNE", real.repo_dir())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let applying = BufReader::new(out)
            .lines()
            .map_while(Result::ok)
            .any(|l| l.ends_with("applying"));
        assert!(applying, "the child did not get to the prune");
        thread::sleep(Duration::from_millis(delay));
        let alive = child.try_wait().unwrap().is_none();
        child.kill().ok();
        child.wait().unwrap();

        let after_kill = real.repo.check(CheckScope::ReadData(100)).unwrap();
        eprintln!(
            "MEASURED kill after {delay} ms (still running: {alive}): check right after {after_kill:?}"
        );
        // Whatever snapshots are left are whole, and at least one is: a kill never leaves a
        // snapshot that cannot be read.
        let left = real.repo.snapshots().unwrap();
        assert!(
            !left.is_empty(),
            "every snapshot was lost by a kill at {delay} ms"
        );
        for snapshot in &left {
            let listed = real.repo.list_dir(&snapshot.id, &TreePath::root());
            assert!(
                listed.is_ok(),
                "a snapshot was left damaged by a kill at {delay} ms: {listed:?}"
            );
        }

        let pin = real.repo.pin();
        if let Planned::Ready(plan) = real.repo.plan_retention(&keep_one(), &pin).unwrap() {
            real.repo.apply_retention(&plan).unwrap();
        }
        let after_next = real.repo.check(CheckScope::ReadData(100)).unwrap();
        assert!(
            after_next.is_clean(),
            "not clean after the next run, kill at {delay} ms: {after_next:?}"
        );
        let last = real.repo.snapshots().unwrap();
        assert_eq!(
            last.len(),
            1,
            "the next run keeps the one that the policy says"
        );
        assert!(real.repo.list_dir(&last[0].id, &TreePath::root()).is_ok());
    }
}
