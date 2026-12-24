#![allow(clippy::unwrap_used)]

use super::*;

fn read_line(list: &[&str]) -> (Result<Line, u8>, String, String) {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let line = read(&args, &mut out, &mut err, Paths::system());
    (
        line,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn the_unit_that_serves_gives_nothing_or_only_the_capture_socket() {
    let line = read_line(&[]).0.unwrap();
    assert!(!line.sweeping && line.capture.is_none());
    assert_eq!(line.paths.state_dir, Paths::system().state_dir);
    let line = read_line(&["--capture", "/run/c.sock"]).0.unwrap();
    assert!(!line.sweeping);
    assert_eq!(line.capture, Some(PathBuf::from("/run/c.sock")));
}

#[test]
fn the_unit_that_sweeps_gives_the_word_alone() {
    let line = read_line(&["sweep"]).0.unwrap();
    assert!(line.sweeping && line.capture.is_none());
}

#[test]
fn the_word_may_come_among_the_options() {
    let line = read_line(&["--state-dir", "/s", "sweep", "--history", "/h"])
        .0
        .unwrap();
    assert!(line.sweeping);
    assert_eq!(line.paths.state_dir, PathBuf::from("/s"));
    assert_eq!(line.paths.history, PathBuf::from("/h"));
}

#[test]
fn every_option_of_the_table_changes_its_own_path_and_no_other() {
    let system = Paths::system();
    let fields = |paths: &Paths| {
        [
            paths.state_dir.clone(),
            paths.mount_root.clone(),
            paths.snapshot_socket.clone(),
            paths.mount_socket.clone(),
            paths.zfs_snapshot_socket.clone(),
            paths.zfs_mount_socket.clone(),
            paths.btrfs_snapshot_socket.clone(),
            paths.btrfs_mount_socket.clone(),
            paths.cycle_socket.clone(),
            paths.history.clone(),
            paths.volumes.clone(),
            paths.guests.clone(),
            paths.guest_socket.clone(),
        ]
    };
    let mut moved = Vec::new();
    for opt in OPTIONS.iter().filter(|opt| opt.long != "capture") {
        let flag = format!("--{}", opt.long);
        let line = read_line(&[flag.as_str(), "/chosen"]).0.unwrap();
        let changes: Vec<usize> = fields(&line.paths)
            .iter()
            .zip(fields(&system).iter())
            .enumerate()
            .filter(|(_, (now, before))| now != before)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(changes.len(), 1, "{}: {changes:?}", opt.long);
        assert_ne!(changes[0], 8, "{} moved the socket of the cycle", opt.long);
        moved.push(changes[0]);
    }
    moved.sort_unstable();
    moved.dedup();
    assert_eq!(moved.len(), 12, "two options moved the same path");
}

#[test]
fn the_last_value_wins_and_a_dash_is_part_of_a_value() {
    let line = read_line(&["--volumes", "/a", "--volumes", "--b"])
        .0
        .unwrap();
    assert_eq!(line.paths.volumes, PathBuf::from("--b"));
}

#[test]
fn a_word_that_is_not_sweep_or_a_second_word_ends_with_two() {
    for list in [
        &["serve"][..],
        &["sweeps"],
        &["sweep", "sweep"],
        &["sweep", "x"],
        &["x", "sweep"],
        &["--capture", "/c", "now"],
    ] {
        let (line, out, err) = read_line(list);
        assert_eq!(line.err(), Some(2), "{list:?}");
        assert!(out.is_empty());
        assert!(
            err.contains("give nothing, or the word sweep")
                && err.contains("Try 'sysdeck-backup-cycle --help'."),
            "{err}"
        );
    }
}

#[test]
fn a_word_that_is_not_text_is_refused() {
    use std::os::unix::ffi::OsStringExt;
    let args = [OsString::from_vec(vec![0xff, 0xfe])];
    let line = read(&args, &mut Vec::new(), &mut Vec::new(), Paths::system());
    assert_eq!(line.err(), Some(2));
}

#[test]
fn what_is_not_an_option_or_has_no_value_ends_with_two() {
    for list in [&["--bogus"][..], &["--history"], &["sweep", "--capture"]] {
        let (line, out, err) = read_line(list);
        assert_eq!(line.err(), Some(2), "{list:?}");
        assert!(out.is_empty());
        assert!(err.contains("Try 'sysdeck-backup-cycle --help'."), "{err}");
    }
}

#[test]
fn the_help_and_the_version_end_with_zero() {
    let (line, out, err) = read_line(&["-h"]);
    assert_eq!(line.err(), Some(0));
    assert!(out.contains("[sweep] [OPTIONS]") && out.contains("--guest-socket SOCKET"));
    assert!(err.is_empty());
    let (line, out, _) = read_line(&["--version"]);
    assert_eq!(line.err(), Some(0));
    assert!(out.starts_with("sysdeck-backup-cycle "), "{out}");
}
