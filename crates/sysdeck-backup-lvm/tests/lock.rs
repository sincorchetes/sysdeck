#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::symlink;
use std::process::{Command, Stdio};

use sysdeck_backup_lvm::{FlockLiveness, RunLock};
use sysdeck_backup_snap::{Liveness, RunId, RunnerError};
use sysdeck_testutil::TempDir;

fn run(n: u64) -> RunId {
    RunId::new(n)
}

#[test]
fn a_run_is_alive_while_its_lock_is_held_and_not_after() {
    let dir = TempDir::new("lock");
    let mut live = FlockLiveness::new(dir.path());
    assert_eq!(live.holds(run(1)), Ok(false), "no such run");
    let lock = RunLock::take(dir.path(), run(1)).unwrap();
    assert_eq!(live.holds(run(1)), Ok(true));
    assert!(
        dir.path().join(format!("{}.lock", run(1))).exists(),
        "the question does not take the file of a run that lives"
    );
    assert_eq!(live.holds(run(2)), Ok(false), "another run is not this one");
    drop(lock);
    assert_eq!(
        live.holds(run(1)),
        Ok(false),
        "a lock file left over holds nothing"
    );
}

#[test]
fn a_run_id_cannot_be_taken_twice_and_a_finished_run_takes_its_file_with_it() {
    let dir = TempDir::new("lock");
    let first = RunLock::take(dir.path(), run(1)).unwrap();
    assert!(matches!(
        RunLock::take(dir.path(), run(1)),
        Err(RunnerError::Busy)
    ));
    let file = dir.path().join(format!("{}.lock", run(1)));
    assert!(file.exists());
    first.release();
    assert!(!file.exists());
    RunLock::take(dir.path(), run(1)).unwrap().release();
}

#[test]
fn two_questions_at_once_do_not_make_a_run_look_alive() {
    let dir = TempDir::new("lock");
    drop(RunLock::take(dir.path(), run(1)).unwrap());
    let (mut one, mut two) = (
        FlockLiveness::new(dir.path()),
        FlockLiveness::new(dir.path()),
    );
    assert_eq!(one.holds(run(1)), Ok(false));
    assert_eq!(two.holds(run(1)), Ok(false));
}

#[test]
fn a_link_in_the_place_of_the_lock_is_not_followed() {
    let dir = TempDir::new("lock");
    let target = dir.path().join("elsewhere");
    fs::write(&target, "").unwrap();
    symlink(&target, dir.path().join(format!("{}.lock", run(1)))).unwrap();
    assert!(matches!(
        RunLock::take(dir.path(), run(1)),
        Err(RunnerError::Failed)
    ));
    assert_eq!(
        FlockLiveness::new(dir.path()).holds(run(1)),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_folder_that_is_not_there_is_an_error_to_take_and_nothing_alive_to_ask() {
    let dir = TempDir::new("lock");
    let missing = dir.path().join("nope");
    assert!(matches!(
        RunLock::take(&missing, run(1)),
        Err(RunnerError::Failed)
    ));
    assert_eq!(FlockLiveness::new(&missing).holds(run(1)), Ok(false));
}

/// The child: takes the lock of run 7 in the folder it is given, says so, and waits to be killed.
#[test]
fn holder_child() {
    let Ok(dir) = std::env::var("SYSDECK_TEST_LOCK_DIR") else {
        return;
    };
    let _lock = RunLock::take(std::path::Path::new(&dir), run(7)).unwrap();
    println!("held");
    std::thread::sleep(std::time::Duration::from_secs(60));
}

#[test]
fn a_run_that_is_killed_is_no_longer_alive_because_the_kernel_lets_go() {
    let dir = TempDir::new("lock");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "holder_child",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env("SYSDECK_TEST_LOCK_DIR", dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(
        lines.map_while(Result::ok).any(|l| l.ends_with("held")),
        "the child never took the lock"
    );
    let mut live = FlockLiveness::new(dir.path());
    assert_eq!(
        live.holds(run(7)),
        Ok(true),
        "alive while the other process holds it"
    );
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(live.holds(run(7)), Ok(false), "dead with its process");
    assert!(
        !dir.path().join(format!("{}.lock", run(7))).exists(),
        "whoever finds the run dead takes its file away"
    );
    assert_eq!(
        live.holds(run(7)),
        Ok(false),
        "and a run with no file is not alive"
    );
}

#[test]
fn a_file_left_over_by_a_run_that_was_stopped_is_taken_away_by_the_first_who_asks() {
    let dir = TempDir::new("lock");
    fs::write(dir.path().join(format!("{}.lock", run(5))), "").unwrap();
    let mut live = FlockLiveness::new(dir.path());
    assert_eq!(live.holds(run(5)), Ok(false));
    assert!(!dir.path().join(format!("{}.lock", run(5))).exists());
    // Only what is not held: a run that lives keeps its file through any number of questions.
    let held = RunLock::take(dir.path(), run(6)).unwrap();
    for _ in 0..3 {
        assert_eq!(live.holds(run(6)), Ok(true));
    }
    assert!(dir.path().join(format!("{}.lock", run(6))).exists());
    drop(held);
}
