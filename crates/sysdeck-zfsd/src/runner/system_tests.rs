use std::{
    os::unix::fs::PermissionsExt,
    time::{Duration, Instant},
};

use sysdeck_core::zfs::Passphrase;
use sysdeck_testutil::TempDir;

use super::*;

const WAIT: Duration = Duration::from_secs(5);

fn tool(dir: &TempDir, body: &str) -> String {
    let path = dir.path().join("zfs");
    let system = "PATH=/run/current-system/sw/bin:/usr/bin:/bin";
    fs::write(&path, format!("#!/bin/sh\n{system}\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path.to_str().unwrap().to_owned()
}

fn command(args: &[&str], stdin: Option<Passphrase>) -> Command {
    Command {
        program: Program::Zfs,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        stdin,
    }
}

#[test]
fn what_zfs_prints_is_the_answer_and_what_it_says_when_it_fails_is_the_error() {
    let dir = TempDir::new("zfsd-tool");
    let fine = tool(&dir, "echo \"$@\"; echo noise >&2");
    let listing = command(&["list", "-H"], None);
    assert_eq!(run_tool(&fine, &listing, WAIT), Ok("list -H\n".to_owned()));
    let failing = tool(&dir, "echo out; echo 'cannot open' >&2; exit 1");
    assert_eq!(
        run_tool(&failing, &listing, WAIT),
        Err("cannot open\nout".to_owned())
    );
}

#[test]
fn the_passphrase_is_one_line_of_its_input_and_nothing_follows_it() {
    let dir = TempDir::new("zfsd-tool-secret");
    let reads = tool(&dir, "cat");
    let secret = Passphrase::new("correct horse battery").unwrap();
    let loading = command(&["load-key"], Some(secret));
    assert_eq!(
        run_tool(&reads, &loading, WAIT),
        Ok("correct horse battery\n".to_owned())
    );
    // With none there is no input at all.
    assert_eq!(
        run_tool(&reads, &command(&[], None), WAIT),
        Ok(String::new())
    );
}

#[test]
fn a_command_that_never_ends_or_never_stops_printing_is_given_up_on() {
    let dir = TempDir::new("zfsd-tool-bounds");
    let nothing = command(&[], None);
    let slow = tool(&dir, "sleep 30");
    let started = Instant::now();
    let stopped = run_tool(&slow, &nothing, Duration::from_millis(200)).unwrap_err();
    assert!(stopped.contains("too long"), "{stopped}");
    assert!(started.elapsed() < WAIT);
    let endless = tool(&dir, "while :; do echo pool/dataset@snapshot; done");
    let stopped = run_tool(&endless, &nothing, WAIT).unwrap_err();
    assert!(stopped.contains("more than is read"), "{stopped}");
    let gone = dir.path().join("gone");
    let stopped = run_tool(gone.to_str().unwrap(), &nothing, WAIT).unwrap_err();
    assert!(stopped.contains("could not be run"), "{stopped}");
}

#[test]
fn where_zfs_is_not_installed_the_runner_says_so_and_runs_nothing() {
    let said = SystemZfs.run(&command(&["version"], None));
    if find(Program::Zfs).is_none() {
        assert_eq!(said, Err("ZFS is not installed".to_owned()));
    } else {
        // Where it is, it prints its own version, or says why it cannot (no module loaded).
        match said {
            Ok(text) => assert!(text.contains("zfs-"), "{text}"),
            Err(why) => assert!(!why.is_empty()),
        }
    }
}

#[test]
fn a_tool_is_the_file_of_its_name_in_the_first_place_that_has_it() {
    let dir = TempDir::new("zfsd-places");
    let (first, second) = (dir.path().join("a"), dir.path().join("b"));
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(second.join("zfs")).unwrap();
    fs::write(second.join("zpool"), "").unwrap();
    let places = [first.to_str().unwrap(), second.to_str().unwrap()];
    assert_eq!(
        find_in(&places, Program::Zpool),
        Some(format!("{}/zpool", places[1]))
    );
    assert_eq!(find_in(&places, Program::Zfs), None, "a folder is not it");
    fs::write(first.join("zpool"), "").unwrap();
    assert_eq!(
        find_in(&places, Program::Zpool),
        Some(format!("{}/zpool", places[0]))
    );
    assert_eq!(find(Program::Zfs), find_in(&PLACES, Program::Zfs));
}
