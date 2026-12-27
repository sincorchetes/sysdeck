//! A command that the caller made: both of its outputs, the line it is given to read, and the
//! same three ways it can be stopped.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::{Duration, Instant};

use sysdeck_backup_proc::{Error, MOST_INPUT, Said, run_said};
use sysdeck_testutil::TempDir;

/// The scripts say where `sleep`, `cat` and `head` are: the caller clears the environment.
const SYSTEM: &str = "PATH=/run/current-system/sw/bin:/usr/bin:/bin";
const WAIT: Duration = Duration::from_secs(5);

fn script(dir: &TempDir, body: &str) -> Command {
    let path = dir.path().join("tool");
    fs::write(&path, format!("#!/bin/sh\n{SYSTEM}\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = Command::new(path);
    command.env_clear();
    command
}

#[test]
fn both_outputs_and_the_end_are_told() {
    let dir = TempDir::new("proc-said");
    let mut fine = script(&dir, "echo out; echo err >&2");
    assert_eq!(
        run_said(&mut fine, None, WAIT, 100),
        Ok(Said {
            success: true,
            stdout: b"out\n".to_vec(),
            stderr: b"err\n".to_vec(),
        })
    );
    let mut failing = script(&dir, "echo why >&2; exit 2");
    let said = run_said(&mut failing, None, WAIT, 100).unwrap();
    assert!(!said.success);
    assert_eq!((said.stdout, said.stderr), (Vec::new(), b"why\n".to_vec()));
}

#[test]
fn what_it_is_given_to_read_reaches_it_and_then_its_input_ends() {
    let dir = TempDir::new("proc-said-input");
    let mut reads = script(&dir, "cat");
    let said = run_said(&mut reads, Some(b"a passphrase\n"), WAIT, 100).unwrap();
    assert_eq!(said.stdout, b"a passphrase\n");
    // With nothing to read there is no input at all: `cat` ends at once.
    let mut nothing = script(&dir, "cat; echo done");
    assert_eq!(
        run_said(&mut nothing, None, WAIT, 100).unwrap().stdout,
        b"done\n"
    );
}

#[test]
fn more_to_read_than_fits_a_pipe_is_refused_before_the_command_starts() {
    let dir = TempDir::new("proc-said-long");
    let mut marks = script(&dir, "echo ran > ran; cat > /dev/null");
    marks.current_dir(dir.path());
    let most = vec![b'x'; MOST_INPUT];
    assert!(run_said(&mut marks, Some(&most), WAIT, 100).is_ok());
    fs::remove_file(dir.path().join("ran")).unwrap();
    let over = vec![b'x'; MOST_INPUT + 1];
    assert_eq!(
        run_said(&mut marks, Some(&over), WAIT, 100),
        Err(Error::Spawn)
    );
    assert!(!dir.path().join("ran").exists());
}

#[test]
fn too_much_on_either_output_is_told_and_exactly_the_most_is_fine() {
    let dir = TempDir::new("proc-said-much");
    let mut exact = script(&dir, "printf 12345; printf 12345 >&2");
    assert!(run_said(&mut exact, None, WAIT, 5).is_ok());
    let mut out = script(&dir, "printf 123456");
    assert_eq!(run_said(&mut out, None, WAIT, 5), Err(Error::TooMuch));
    let mut err = script(&dir, "printf 123456 >&2");
    assert_eq!(run_said(&mut err, None, WAIT, 5), Err(Error::TooMuch));
    // One that never stops printing is stopped by the bound, not by the deadline.
    let mut endless = script(&dir, "while :; do echo more >&2; done");
    let started = Instant::now();
    assert_eq!(
        run_said(&mut endless, None, WAIT, 1000),
        Err(Error::TooMuch)
    );
    assert!(started.elapsed() < WAIT);
}

#[test]
fn a_command_past_its_deadline_is_abandoned() {
    let dir = TempDir::new("proc-said-slow");
    let mut slow = script(&dir, "sleep 30");
    let started = Instant::now();
    let deadline = Duration::from_millis(200);
    assert_eq!(
        run_said(&mut slow, None, deadline, 100),
        Err(Error::TimedOut)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_program_that_is_not_there_is_not_started() {
    let mut missing = Command::new("/nonexistent/sysdeck-tool");
    assert_eq!(run_said(&mut missing, None, WAIT, 100), Err(Error::Spawn));
}
