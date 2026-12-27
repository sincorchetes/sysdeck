//! The real runner of ufw against scripts in its place: what it says, and that a command is
//! bounded in time and in what it may print.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    time::{Duration, Instant},
};

use sysdeck_testutil::TempDir;
use sysdeck_ufwd::runner::run_tool;

const WAIT: Duration = Duration::from_secs(5);

fn tool(dir: &TempDir, body: &str) -> PathBuf {
    let path = dir.path().join("ufw");
    let system = "PATH=/run/current-system/sw/bin:/usr/bin:/bin";
    fs::write(&path, format!("#!/bin/sh\n{system}\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| (*a).to_owned()).collect()
}

#[test]
fn what_ufw_prints_is_the_answer_and_what_it_says_when_it_fails_is_the_error() {
    let dir = TempDir::new("ufwd-tool");
    let fine = tool(&dir, "echo \"$@\"; echo noise >&2");
    assert_eq!(
        run_tool(&fine, &args(&["show", "added"]), WAIT),
        Ok("show added\n".to_owned())
    );
    let failing = tool(&dir, "echo out; echo 'ERROR: no' >&2; exit 1");
    assert_eq!(
        run_tool(&failing, &[], WAIT),
        Err("ERROR: no\nout\n".to_owned())
    );
}

#[test]
fn it_is_given_no_environment_but_the_one_named() {
    let dir = TempDir::new("ufwd-tool-env");
    assert!(std::env::var_os("HOME").is_some());
    let says = tool(&dir, "echo \"${HOME-unset} $LC_ALL\"");
    assert_eq!(run_tool(&says, &[], WAIT), Ok("unset C.UTF-8\n".to_owned()));
}

#[test]
fn a_command_that_never_ends_or_never_stops_printing_is_given_up_on() {
    let dir = TempDir::new("ufwd-tool-bounds");
    let slow = tool(&dir, "sleep 30");
    let started = Instant::now();
    let stopped = run_tool(&slow, &[], Duration::from_millis(200)).unwrap_err();
    assert!(stopped.contains("too long"), "{stopped}");
    assert!(started.elapsed() < WAIT);
    let endless = tool(&dir, "while :; do echo rule; done");
    let stopped = run_tool(&endless, &[], WAIT).unwrap_err();
    assert!(stopped.contains("more than is read"), "{stopped}");
    assert!(
        run_tool(&dir.path().join("gone"), &[], WAIT)
            .unwrap_err()
            .contains("could not be run")
    );
}

#[test]
fn where_ufw_is_not_installed_the_runner_says_so_and_runs_nothing() {
    use sysdeck_ufwd::runner::{SystemUfw, Ufw};
    let installed = ["/usr/sbin/ufw", "/usr/bin/ufw"]
        .iter()
        .any(|place| std::path::Path::new(place).is_file());
    if !installed {
        assert_eq!(
            SystemUfw.run(&args(&["show", "added"])),
            Err("ufw is not installed".to_owned())
        );
    }
}
