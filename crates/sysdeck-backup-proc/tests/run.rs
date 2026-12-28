//! One command as a process: what it printed, how it ended, what it was given and what it was not,
//! and the three ways it can be stopped (not started, too slow, too much).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sysdeck_backup_proc::{Error, Output, run};
use sysdeck_testutil::TempDir;

/// The tools run with a clean `PATH`: the scripts that need `sleep` or `head` say where they are.
const SYSTEM: &str = "PATH=/run/current-system/sw/bin:/usr/bin:/bin";
const WAIT: Duration = Duration::from_secs(5);

fn script(dir: &TempDir, name: &str, body: &str) -> PathBuf {
    let path = dir.path().join(name);
    sysdeck_testutil::write_executable(&path, &format!("#!/bin/sh\n{body}\n"));
    path
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| (*a).to_owned()).collect()
}

fn go(program: &Path, list: &[&str], dir: &TempDir) -> Result<Output, Error> {
    run(program, &args(list), dir.path(), WAIT, 1 << 20)
}

fn said(text: &str) -> Result<Output, Error> {
    Ok(Output {
        success: true,
        stdout: text.as_bytes().to_vec(),
    })
}

#[test]
fn a_command_says_what_it_printed_and_how_it_ended() {
    let dir = TempDir::new("proc-ends");
    let echo = script(&dir, "echo", "echo \"$@\"");
    assert_eq!(go(&echo, &["a b", "c"], &dir), said("a b c\n"));
    let no = script(&dir, "no", "echo no; exit 3");
    assert_eq!(
        go(&no, &[], &dir),
        Ok(Output {
            success: false,
            stdout: b"no\n".to_vec()
        })
    );
    let silent = script(&dir, "silent", "exit 0");
    assert_eq!(go(&silent, &[], &dir), said(""));
}

#[test]
fn the_environment_is_clean_and_the_path_is_the_one_that_was_given() {
    let dir = TempDir::new("proc-env");
    let env = script(&dir, "env", "echo \"[$LC_ALL][$HOME][$PATH][$USER]\"");
    let seen = go(&env, &[], &dir).unwrap().stdout;
    assert_eq!(
        String::from_utf8(seen).unwrap(),
        format!("[C][][{}][]\n", dir.path().display())
    );
    let call = script(&dir, "call", "echo \"[$LIBMOUNT_FORCE_MOUNT2]\"");
    assert_eq!(
        go(&call, &[], &dir),
        said("[always]\n"),
        "mount is told to ask in the way that a profile of AppArmor sees"
    );
}

#[test]
fn an_argument_is_never_read_by_a_shell_and_the_input_is_nothing() {
    let dir = TempDir::new("proc-args");
    let first = script(&dir, "first", "echo \"$1\"");
    let text = "$(echo x); `id` ; *";
    assert_eq!(go(&first, &[text], &dir), said(&format!("{text}\n")));
    let reads = script(&dir, "reads", &format!("{SYSTEM}; cat; echo end"));
    assert_eq!(
        go(&reads, &[], &dir),
        said("end\n"),
        "it has no input to read"
    );
}

#[test]
fn what_a_command_writes_on_its_error_output_goes_nowhere() {
    let dir = TempDir::new("proc-stderr");
    let noisy = script(&dir, "noisy", "echo secret >&2; echo out");
    assert_eq!(go(&noisy, &[], &dir), said("out\n"));
}

#[test]
fn a_command_that_is_not_there_is_not_started() {
    let dir = TempDir::new("proc-missing");
    assert_eq!(go(&dir.path().join("nope"), &[], &dir), Err(Error::Spawn));
    assert_eq!(
        go(dir.path(), &[], &dir),
        Err(Error::Spawn),
        "a folder is not a program"
    );
}

#[test]
fn a_command_past_its_deadline_is_abandoned_without_waiting_for_it() {
    let dir = TempDir::new("proc-slow");
    let slow = script(&dir, "slow", &format!("{SYSTEM}; sleep 30"));
    let started = Instant::now();
    let done = run(&slow, &[], dir.path(), Duration::from_millis(100), 1 << 20);
    assert_eq!(done, Err(Error::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(started.elapsed() >= Duration::from_millis(100));
}

#[test]
fn a_command_that_ends_just_before_its_deadline_is_not_cut() {
    let dir = TempDir::new("proc-edge");
    let almost = script(&dir, "almost", &format!("{SYSTEM}; sleep 0.4; echo done"));
    let done = run(&almost, &[], dir.path(), Duration::from_secs(10), 1 << 20);
    assert_eq!(done, said("done\n"));
    assert_eq!(
        run(
            &almost,
            &[],
            dir.path(),
            Duration::from_millis(100),
            1 << 20
        ),
        Err(Error::TimedOut)
    );
}

#[test]
fn more_output_than_may_be_read_is_an_error_and_exactly_that_much_is_not() {
    let dir = TempDir::new("proc-cap");
    let print = |n: usize| {
        script(
            &dir,
            &format!("print{n}"),
            &format!("{SYSTEM}; head -c {n} /dev/zero | tr '\\0' a"),
        )
    };
    let most = 1000;
    let exact = run(&print(most), &[], dir.path(), Duration::from_secs(20), most).unwrap();
    assert_eq!((exact.success, exact.stdout.len()), (true, most));
    let over = run(
        &print(most + 1),
        &[],
        dir.path(),
        Duration::from_secs(20),
        most,
    );
    assert_eq!(over, Err(Error::TooMuch));
    let none = run(&print(1), &[], dir.path(), Duration::from_secs(20), 0);
    assert_eq!(
        none,
        Err(Error::TooMuch),
        "nothing may be read when nothing is allowed"
    );
}

#[test]
fn output_that_is_not_text_is_given_as_the_bytes_it_is() {
    let dir = TempDir::new("proc-bytes");
    let bytes = script(&dir, "bytes", "printf '\\377\\376'");
    assert_eq!(go(&bytes, &[], &dir).unwrap().stdout, [0xff, 0xfe]);
}

#[test]
fn a_program_that_is_busy_to_exec_is_tried_again_and_one_that_is_missing_is_not() {
    use std::fs::OpenOptions;
    let dir = TempDir::new("proc-busy");
    let busy = script(&dir, "busy", "echo up");
    // A file that is open for writing cannot be executed (`ETXTBSY`): the program that is being
    // replaced by an update is like that for a moment.
    let writer = OpenOptions::new().append(true).open(&busy).unwrap();
    let closer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(writer);
    });
    assert_eq!(go(&busy, &[], &dir), said("up\n"));
    closer.join().unwrap();
    let started = Instant::now();
    assert_eq!(go(&dir.path().join("none"), &[], &dir), Err(Error::Spawn));
    assert!(
        started.elapsed() < Duration::from_millis(300),
        "no second try"
    );
}
