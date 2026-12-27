#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use sysdeck_backup_proc::ToolDirs;
use sysdeck_backup_zfs::{Call, Exec, ExecError, MOST_OUTPUT, Output, Tool};
use sysdeck_backup_zfs_run::{Deadlines, RealExec};
use sysdeck_testutil::TempDir;

fn call(tool: Tool, args: &[&str]) -> Call {
    Call {
        tool,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
    }
}

/// A folder with a `zfs`, a `mount` and an `umount` that run the same script.
/// The scripts that need `sleep` or `head` say where to find them: the tool runs with a clean `PATH`.
const SYSTEM: &str = "PATH=/run/current-system/sw/bin:/usr/bin:/bin";

fn tools(script: &str) -> TempDir {
    let dir = TempDir::new("zfs-run-exec");
    for name in ["zfs", "mount", "umount"] {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir
}

fn quick(dir: &Path, ms: u64) -> RealExec {
    RealExec::new(
        &ToolDirs::one(dir),
        Deadlines {
            quick: Duration::from_millis(ms),
            slow: Duration::from_secs(30),
        },
    )
}

#[test]
fn the_standard_deadlines_are_thirty_seconds_to_read_and_two_minutes_to_destroy_and_mount() {
    assert_eq!(Deadlines::STANDARD.quick, Duration::from_secs(30));
    assert_eq!(Deadlines::STANDARD.slow, Duration::from_secs(120));
}

#[test]
fn each_call_has_the_deadline_of_what_it_does() {
    let d = Deadlines {
        quick: Duration::from_secs(1),
        slow: Duration::from_secs(2),
    };
    for quick_args in ["get", "list", "holds", "hold", "release", "snapshot"] {
        assert_eq!(
            d.of(&call(Tool::Zfs, &[quick_args, "x"])),
            d.quick,
            "{quick_args}"
        );
    }
    assert_eq!(d.of(&call(Tool::Zfs, &["destroy", "x"])), d.slow);
    assert_eq!(d.of(&call(Tool::Mount, &["-t", "zfs"])), d.slow);
    assert_eq!(d.of(&call(Tool::Umount, &["/x"])), d.slow);
    assert_eq!(d.of(&call(Tool::Zfs, &[])), d.quick);
}

#[test]
fn a_command_says_what_it_printed_and_how_it_ended() {
    let dir = tools("echo \"$@\"");
    let mut exec = quick(dir.path(), 5000);
    assert_eq!(
        exec.run(&call(Tool::Zfs, &["get", "a b"])),
        Ok(Output::ok("get a b\n"))
    );
    let dir = tools("echo no; exit 3");
    let mut exec = quick(dir.path(), 5000);
    assert_eq!(
        exec.run(&call(Tool::Mount, &[])),
        Ok(Output {
            success: false,
            stdout: "no\n".into()
        })
    );
}

#[test]
fn each_tool_is_its_own_program_in_the_folder() {
    let dir = TempDir::new("zfs-run-tools");
    for name in ["zfs", "mount", "umount"] {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\necho {name}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut exec = quick(dir.path(), 5000);
    for (tool, name) in [
        (Tool::Zfs, "zfs"),
        (Tool::Mount, "mount"),
        (Tool::Umount, "umount"),
    ] {
        assert_eq!(
            exec.run(&call(tool, &[])),
            Ok(Output::ok(&format!("{name}\n")))
        );
    }
}

#[test]
fn the_environment_is_clean_and_the_tool_is_only_looked_for_in_its_folder() {
    let dir = tools("echo \"[$LC_ALL][$HOME][$PATH]\"");
    let mut exec = quick(dir.path(), 5000);
    let seen = exec.run(&call(Tool::Zfs, &[])).unwrap().stdout;
    assert_eq!(seen, format!("[C][][{}]\n", dir.path().display()));
    let empty = TempDir::new("zfs-run-empty");
    let mut exec = quick(empty.path(), 5000);
    assert_eq!(exec.run(&call(Tool::Zfs, &[])), Err(ExecError::Spawn));
}

#[test]
fn an_argument_is_never_read_by_a_shell() {
    let dir = tools("echo \"$1\"");
    let mut exec = quick(dir.path(), 5000);
    let text = "$(echo x); `id` ; *";
    assert_eq!(
        exec.run(&call(Tool::Zfs, &[text])),
        Ok(Output::ok(&format!("{text}\n")))
    );
}

#[test]
fn a_command_past_its_deadline_is_abandoned_without_waiting_for_it() {
    let dir = tools(&format!("{SYSTEM}; sleep 30"));
    let mut exec = quick(dir.path(), 100);
    let started = Instant::now();
    assert_eq!(
        exec.run(&call(Tool::Zfs, &["get"])),
        Err(ExecError::TimedOut)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(started.elapsed() >= Duration::from_millis(100));
}

#[test]
fn a_slow_call_is_not_cut_at_the_quick_deadline() {
    let dir = tools(&format!("{SYSTEM}; sleep 0.4; echo done"));
    let mut exec = quick(dir.path(), 100);
    assert_eq!(
        exec.run(&call(Tool::Zfs, &["destroy", "x"])),
        Ok(Output::ok("done\n"))
    );
    assert_eq!(
        exec.run(&call(Tool::Zfs, &["get"])),
        Err(ExecError::TimedOut)
    );
}

#[test]
fn more_output_than_may_be_read_is_an_error_and_exactly_that_much_is_not() {
    let dir = tools(&format!(
        "{SYSTEM}; head -c {} /dev/zero | tr '\\0' a",
        MOST_OUTPUT + 1
    ));
    let mut exec = quick(dir.path(), 20_000);
    assert_eq!(exec.run(&call(Tool::Zfs, &[])), Err(ExecError::TooMuch));
    let dir = tools(&format!(
        "{SYSTEM}; head -c {MOST_OUTPUT} /dev/zero | tr '\\0' a"
    ));
    let mut exec = quick(dir.path(), 20_000);
    assert_eq!(
        exec.run(&call(Tool::Zfs, &[])).unwrap().stdout.len(),
        MOST_OUTPUT
    );
}

#[test]
fn output_that_is_not_text_is_an_error() {
    let dir = tools("printf '\\377\\376'");
    let mut exec = quick(dir.path(), 5000);
    assert_eq!(exec.run(&call(Tool::Zfs, &[])), Err(ExecError::Spawn));
}

#[test]
fn what_a_command_writes_on_its_error_output_goes_nowhere() {
    let dir = tools("echo secret >&2");
    let mut exec = quick(dir.path(), 5000);
    assert_eq!(exec.run(&call(Tool::Zfs, &[])), Ok(Output::ok("")));
}

#[test]
fn a_tool_that_is_busy_to_exec_is_tried_again_and_one_that_is_missing_is_not() {
    use std::fs::OpenOptions;
    let dir = tools("echo up");
    let path = dir.path().join("zfs");
    // A file that is open for writing cannot be executed (`ETXTBSY`): the program that is being
    // replaced by an update is like that for a moment.
    let writer = OpenOptions::new().append(true).open(&path).unwrap();
    let closer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(writer);
    });
    let mut exec = quick(dir.path(), 5000);
    assert_eq!(exec.run(&call(Tool::Zfs, &[])), Ok(Output::ok("up\n")));
    closer.join().unwrap();
    let empty = TempDir::new("zfs-run-missing");
    let mut exec = quick(empty.path(), 5000);
    let started = Instant::now();
    assert_eq!(exec.run(&call(Tool::Zfs, &[])), Err(ExecError::Spawn));
    assert!(
        started.elapsed() < Duration::from_millis(300),
        "no second try"
    );
}

#[test]
fn a_tool_is_taken_from_the_first_folder_that_has_it_and_the_path_is_the_list() {
    let (first, second) = (TempDir::new("zfs-run-1st"), TempDir::new("zfs-run-2nd"));
    for (dir, name, body) in [
        (&first, "zfs", "echo first-zfs"),
        (&second, "zfs", "echo second-zfs"),
        (&second, "mount", "echo \"$PATH\""),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let list = format!("{}:{}", first.path().display(), second.path().display());
    let mut run = RealExec::new(
        &ToolDirs::parse(&list).unwrap(),
        Deadlines {
            quick: Duration::from_secs(5),
            slow: Duration::from_secs(30),
        },
    );
    assert_eq!(
        run.run(&call(Tool::Zfs, &[])),
        Ok(Output::ok("first-zfs\n"))
    );
    assert_eq!(
        run.run(&call(Tool::Mount, &[])),
        Ok(Output::ok(&format!("{list}\n")))
    );
}
