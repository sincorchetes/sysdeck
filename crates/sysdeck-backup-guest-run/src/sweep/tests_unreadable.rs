#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::symlink;

use super::tests::{folder, libvirt, record, uuid, world};
use super::*;

fn names(state: &StateDir) -> Vec<String> {
    let mut names = state.names(100).unwrap();
    names.sort();
    names
}

const BAD: &str = "0000000000000001.frozen";
const KEPT: &str = "0000000000000001.frozen.unreadable";

fn mkfifo(path: &std::path::Path) {
    // Made without starting a program (see `statedir`): a fork while another test holds a lock keeps it.
    rustix::fs::mknodat(
        rustix::fs::CWD,
        path,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
}

#[test]
fn a_journal_that_cannot_be_read_thaws_the_machines_of_the_profile_and_is_kept_apart() {
    let (dir, state) = folder();
    let hv = libvirt(world(3));
    fs::write(dir.path().join(BAD), "garbage, not a journal\n").unwrap();
    let profile = [uuid(0), uuid(2)];
    let report = sweep(&state, &hv, Some(&profile)).unwrap();
    assert_eq!(
        (
            report.thawed,
            report.unreadable_moved,
            report.unreadable_kept,
            report.failed
        ),
        (2, 1, 0, 0)
    );
    assert!(report.clean());
    // The ones of the profile; the one that is not in it is not guessed at.
    assert_eq!(hv.frozen(), [uuid(1)]);
    assert_eq!(names(&state), [KEPT]);
    assert_eq!(
        fs::read_to_string(dir.path().join(KEPT)).unwrap(),
        "garbage, not a journal\n"
    );
}

#[test]
fn every_way_of_not_being_a_journal_is_the_same() {
    for case in ["uppercase", "long", "link", "pipe", "folder", "twice"] {
        let (dir, state) = folder();
        let hv = libvirt(world(1));
        let path = dir.path().join(BAD);
        let victim = dir.path().join("victim");
        fs::write(&victim, "frozen=00000000-0000-0000-0000-000000000001\n").unwrap();
        match case {
            "uppercase" => fs::write(&path, "frozen=5D1C3A6E-0B0A-4E5B-9B61-7A2F3C0E8D11\n").unwrap(),
            "long" => fs::write(&path, "x".repeat(MAX_FROZEN_BYTES_FOR_TEST + 1)).unwrap(),
            "link" => symlink(&victim, &path).unwrap(),
            "pipe" => mkfifo(&path),
            "folder" => fs::create_dir(&path).unwrap(),
            _ => fs::write(
                &path,
                "frozen=00000000-0000-0000-0000-000000000001\nfrozen=00000000-0000-0000-0000-000000000001\n",
            )
            .unwrap(),
        }
        let report = sweep(&state, &hv, Some(&[uuid(0)])).unwrap();
        assert_eq!((report.unreadable_moved, report.thawed), (1, 1), "{case}");
        assert!(hv.frozen().is_empty(), "{case}");
        assert!(dir.path().join(KEPT).symlink_metadata().is_ok(), "{case}");
        assert!(dir.path().join(BAD).symlink_metadata().is_err(), "{case}");
        // What the link pointed to was not read as a journal, moved or touched.
        assert_eq!(
            fs::read_to_string(&victim).unwrap(),
            "frozen=00000000-0000-0000-0000-000000000001\n",
            "{case}"
        );
    }
}

const MAX_FROZEN_BYTES_FOR_TEST: usize = sysdeck_backup_guest::MAX_FROZEN_BYTES;

#[test]
fn with_no_profile_to_go_by_the_journal_stays_where_it_is_and_the_sweep_says_it_is_not_clean() {
    let (dir, state) = folder();
    let hv = libvirt(world(2));
    fs::write(dir.path().join(BAD), "garbage\n").unwrap();
    let report = sweep(&state, &hv, None).unwrap();
    assert_eq!(
        (
            report.unreadable_kept,
            report.unreadable_moved,
            report.thawed
        ),
        (1, 0, 0)
    );
    assert!(!report.clean());
    assert_eq!(hv.frozen().len(), 2);
    assert_eq!(names(&state), [BAD]);
}

#[test]
fn a_machine_of_the_profile_that_cannot_be_thawed_keeps_the_journal_for_the_next_sweep() {
    let (dir, state) = folder();
    let mut world = world(2);
    world.domains[1].agent = false;
    let hv = libvirt(world.clone());
    fs::write(dir.path().join(BAD), "garbage\n").unwrap();
    fs::write(dir.path().join("0000000000000001.lock"), "").unwrap();
    let profile = [uuid(0), uuid(1)];
    let report = sweep(&state, &hv, Some(&profile)).unwrap();
    assert_eq!(
        (
            report.thawed,
            report.failed,
            report.unreadable_kept,
            report.unreadable_moved
        ),
        (1, 1, 1, 0)
    );
    assert_eq!(hv.frozen(), [uuid(1)]);
    // The lock of the run stays while its journal does.
    assert_eq!(names(&state), [BAD, "0000000000000001.lock"]);
    world.domains[1].agent = true;
    hv.set_world(world);
    let again = sweep(&state, &hv, Some(&profile)).unwrap();
    assert_eq!(
        (again.thawed, again.unreadable_moved, again.failed),
        (2, 1, 0)
    );
    assert_eq!(names(&state), [KEPT]);
}

#[test]
fn a_machine_of_the_profile_that_libvirt_does_not_have_is_done() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    fs::write(dir.path().join(BAD), "garbage\n").unwrap();
    let report = sweep(&state, &hv, Some(&[uuid(0), uuid(9)])).unwrap();
    assert_eq!((report.thawed, report.unreadable_moved), (2, 1));
}

#[test]
fn a_run_that_is_alive_keeps_even_a_journal_that_cannot_be_read() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    fs::write(dir.path().join(BAD), "garbage\n").unwrap();
    let _held = Journal::new(&state, RunId::new(1)).hold().unwrap();
    let report = sweep(&state, &hv, Some(&[uuid(0)])).unwrap();
    assert_eq!(
        (report.kept_alive, report.thawed, report.unreadable_moved),
        (1, 0, 0)
    );
    assert_eq!(hv.frozen(), [uuid(0)]);
}

fn kept_runs(state: &StateDir) -> Vec<String> {
    names(state)
        .into_iter()
        .filter(|name| name.ends_with(".frozen.unreadable"))
        .collect()
}

#[test]
fn only_the_newest_sixteen_are_kept_and_the_oldest_go() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    for run in 1..=18u64 {
        fs::write(dir.path().join(format!("{run:016x}.frozen")), "garbage\n").unwrap();
    }
    let report = sweep(&state, &hv, Some(&[uuid(0)])).unwrap();
    assert_eq!(
        (report.unreadable_moved, report.unreadable_dropped),
        (18, 2)
    );
    let kept = kept_runs(&state);
    assert_eq!(kept.len(), MAX_UNREADABLE);
    assert_eq!(
        kept.first().map(String::as_str),
        Some("0000000000000003.frozen.unreadable")
    );
    assert_eq!(
        kept.last().map(String::as_str),
        Some("0000000000000012.frozen.unreadable")
    );
}

#[test]
fn what_was_kept_before_counts_for_the_bound_and_exactly_sixteen_drops_nothing() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    for run in 10..26u64 {
        fs::write(
            dir.path().join(format!("{run:016x}.frozen.unreadable")),
            "old\n",
        )
        .unwrap();
    }
    assert_eq!(sweep(&state, &hv, Some(&[])).unwrap().unreadable_dropped, 0);
    assert_eq!(kept_runs(&state).len(), MAX_UNREADABLE);
    fs::write(dir.path().join(format!("{:016x}.frozen", 40)), "garbage\n").unwrap();
    let report = sweep(&state, &hv, Some(&[uuid(0)])).unwrap();
    assert_eq!((report.unreadable_moved, report.unreadable_dropped), (1, 1));
    let kept = kept_runs(&state);
    assert_eq!(kept.len(), MAX_UNREADABLE);
    assert!(!kept.contains(&"000000000000000a.frozen.unreadable".to_owned()));
    assert!(kept.contains(&format!("{:016x}.frozen.unreadable", 40)));
}

#[test]
fn a_legible_journal_is_not_kept_apart_and_a_dead_run_with_both_is_swept_once() {
    let (_dir, state) = folder();
    let hv = libvirt(world(2));
    record(&state, 1, &[uuid(0)]);
    let report = sweep(&state, &hv, Some(&[uuid(1)])).unwrap();
    assert_eq!((report.thawed, report.unreadable_moved), (1, 0));
    assert_eq!(hv.frozen(), [uuid(1)]);
    assert!(names(&state).is_empty());
}
