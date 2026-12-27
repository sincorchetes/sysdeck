#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use sysdeck_backup_btrfs::{Call, Exec, ExecError, MOST_OUTPUT, Output, Tool};
use sysdeck_backup_btrfs_run::{Deadlines, RealExec};
use sysdeck_backup_proc::ToolDirs;
use sysdeck_testutil::TempDir;

const SYSTEM: &str = "PATH=/run/current-system/sw/bin:/usr/bin:/bin";

fn call(tool: Tool, args: &[&str]) -> Call {
    Call {
        tool,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
    }
}

/// A folder with a `btrfs`, a `mount` and an `umount` that run the same script.
fn tools(script: &str) -> TempDir {
    let dir = TempDir::new("btrfs-run-exec");
    for name in ["btrfs", "mount", "umount"] {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir
}

fn exec(dir: &Path, quick_ms: u64) -> RealExec {
    RealExec::new(
        &ToolDirs::one(dir),
        Deadlines {
            quick: Duration::from_millis(quick_ms),
            slow: Duration::from_secs(30),
        },
    )
}

#[test]
fn the_standard_deadlines_are_thirty_seconds_to_read_and_two_minutes_to_delete_and_mount() {
    assert_eq!(Deadlines::STANDARD.quick, Duration::from_secs(30));
    assert_eq!(Deadlines::STANDARD.slow, Duration::from_secs(120));
}

#[test]
fn each_call_has_the_deadline_of_what_it_does() {
    let d = Deadlines {
        quick: Duration::from_secs(1),
        slow: Duration::from_secs(2),
    };
    let quick = [
        &["subvolume", "list", "-u", "-q", "-R", "/x"][..],
        &["subvolume", "show", "/x"],
        &["subvolume", "snapshot", "-r", "/a", "/b"],
        &["filesystem", "usage", "-b", "/x"],
        &["filesystem", "show", "/x"],
        &["subvolume"],
        &["delete"],
        &[],
    ];
    for args in quick {
        assert_eq!(d.of(&call(Tool::Btrfs, args)), d.quick, "{args:?}");
    }
    assert_eq!(
        d.of(&call(Tool::Btrfs, &["subvolume", "delete", "/x"])),
        d.slow
    );
    assert_eq!(d.of(&call(Tool::Mount, &["-t", "btrfs"])), d.slow);
    assert_eq!(d.of(&call(Tool::Umount, &["/x"])), d.slow);
}

#[test]
fn each_tool_is_its_own_program_in_the_folder_and_what_it_printed_is_read() {
    let dir = TempDir::new("btrfs-run-tools");
    for name in ["btrfs", "mount", "umount"] {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\necho {name} \"$@\"\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut run = exec(dir.path(), 5000);
    for (tool, name) in [
        (Tool::Btrfs, "btrfs"),
        (Tool::Mount, "mount"),
        (Tool::Umount, "umount"),
    ] {
        assert_eq!(
            run.run(&call(tool, &["a b"])),
            Ok(Output::ok(&format!("{name} a b\n")))
        );
    }
}

#[test]
fn a_command_that_fails_or_is_missing_or_too_slow_or_says_too_much_is_said() {
    let failing = tools("echo no; exit 3");
    assert_eq!(
        exec(failing.path(), 5000).run(&call(Tool::Btrfs, &[])),
        Ok(Output {
            success: false,
            stdout: "no\n".into()
        })
    );
    let empty = TempDir::new("btrfs-run-empty");
    assert_eq!(
        exec(empty.path(), 5000).run(&call(Tool::Btrfs, &[])),
        Err(ExecError::Spawn)
    );
    let slow = tools(&format!("{SYSTEM}; sleep 30"));
    let started = Instant::now();
    assert_eq!(
        exec(slow.path(), 100).run(&call(Tool::Btrfs, &["subvolume", "list"])),
        Err(ExecError::TimedOut)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    let more = tools(&format!(
        "{SYSTEM}; head -c {} /dev/zero | tr '\\0' a",
        MOST_OUTPUT + 1
    ));
    assert_eq!(
        exec(more.path(), 20_000).run(&call(Tool::Btrfs, &[])),
        Err(ExecError::TooMuch)
    );
}

#[test]
fn a_slow_call_is_not_cut_at_the_quick_deadline() {
    let dir = tools(&format!("{SYSTEM}; sleep 0.4; echo done"));
    let mut run = exec(dir.path(), 100);
    assert_eq!(
        run.run(&call(Tool::Btrfs, &["subvolume", "delete", "/x"])),
        Ok(Output::ok("done\n"))
    );
    assert_eq!(
        run.run(&call(Tool::Btrfs, &["subvolume", "show"])),
        Err(ExecError::TimedOut)
    );
}

#[test]
fn what_is_not_text_is_read_lossily_so_that_one_strange_name_does_not_stop_the_others() {
    let dir = tools("printf 'ID 1 path caf\\351\\n'");
    let said = exec(dir.path(), 5000).run(&call(Tool::Btrfs, &[])).unwrap();
    assert!(said.success);
    assert_eq!(said.stdout, "ID 1 path caf\u{fffd}\n");
}

#[test]
fn a_tool_is_taken_from_the_first_folder_that_has_it_and_the_path_is_the_list() {
    let (first, second) = (TempDir::new("btrfs-run-1st"), TempDir::new("btrfs-run-2nd"));
    for (dir, name, body) in [
        (&first, "btrfs", "echo first-btrfs"),
        (&second, "btrfs", "echo second-btrfs"),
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
        run.run(&call(Tool::Btrfs, &[])),
        Ok(Output::ok("first-btrfs\n"))
    );
    assert_eq!(
        run.run(&call(Tool::Mount, &[])),
        Ok(Output::ok(&format!("{list}\n")))
    );
}
