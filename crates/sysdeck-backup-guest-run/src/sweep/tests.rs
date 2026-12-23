#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use sysdeck_libvirt::{FakeHypervisor, World, sample_uuid};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

use super::*;

pub(super) fn folder() -> (TempDir, StateDir) {
    let dir = TempDir::new("guest-run-sweep");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let state = StateDir::open(dir.path()).unwrap();
    (dir, state)
}

pub(super) fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&sample_uuid(index)).unwrap()
}

/// `count` machines that run, with an agent that answers, all of them frozen.
pub(super) fn world(count: usize) -> World {
    let mut world = World::sample(count);
    for domain in &mut world.domains {
        domain.raw.state = 1;
        domain.frozen = true;
    }
    world
}

pub(super) fn libvirt(world: World) -> FakeHypervisor {
    FakeHypervisor::new(Connection::System, world)
}

pub(super) fn record(state: &StateDir, run: u64, machines: &[DomainUuid]) {
    Journal::new(state, RunId::new(run))
        .record(machines)
        .unwrap();
}

fn frozen_names(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn what_a_dead_run_left_is_thawed_and_its_journal_goes() {
    let (dir, state) = folder();
    let hv = libvirt(world(3));
    record(&state, 1, &[uuid(0), uuid(1)]);
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!((report.thawed, report.failed), (2, 0));
    assert!(report.clean());
    assert_eq!(hv.frozen(), [uuid(2)]);
    assert!(frozen_names(&dir).is_empty());
}

#[test]
fn a_machine_that_is_off_or_gone_has_nothing_to_thaw_and_counts_as_done() {
    let (dir, state) = folder();
    let mut world = world(2);
    world.domains[0].raw.state = 5;
    let hv = libvirt(world);
    let gone = uuid(9);
    record(&state, 1, &[uuid(0), gone, uuid(1)]);
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!((report.thawed, report.failed), (3, 0));
    assert!(hv.frozen().is_empty());
    assert!(frozen_names(&dir).is_empty());
}

#[test]
fn what_could_not_be_thawed_stays_in_the_journal_and_only_that() {
    let (dir, state) = folder();
    let mut world = world(2);
    world.domains[1].agent = false;
    let hv = libvirt(world.clone());
    record(&state, 1, &[uuid(0), uuid(1)]);
    let _ = Journal::new(&state, RunId::new(1)).hold().map(drop);
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!((report.thawed, report.failed), (1, 1));
    assert!(!report.clean());
    assert_eq!(hv.frozen(), [uuid(1)]);
    assert_eq!(
        Journal::new(&state, RunId::new(1)).read(),
        Ok(Some(vec![uuid(1)]))
    );
    // The lock of the run stays while its journal does, and goes with it.
    assert!(frozen_names(&dir).contains(&"0000000000000001.lock".to_owned()));
    // The first machine was thawed by the first sweep; the agent of the second is back.
    world.domains[0].frozen = false;
    world.domains[1].agent = true;
    hv.set_world(world);
    let again = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!((again.thawed, again.failed, again.removed), (1, 0, 1));
    assert!(hv.frozen().is_empty());
    assert!(frozen_names(&dir).is_empty());
}

#[test]
fn a_run_that_is_alive_is_left_alone_and_a_run_that_died_is_not() {
    let (dir, state) = folder();
    let hv = libvirt(world(2));
    record(&state, 1, &[uuid(0)]);
    record(&state, 2, &[uuid(1)]);
    let held = Journal::new(&state, RunId::new(1)).hold().unwrap();
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!((report.kept_alive, report.thawed), (1, 1));
    assert_eq!(hv.frozen(), [uuid(0)]);
    assert_eq!(
        frozen_names(&dir),
        ["0000000000000001.frozen", "0000000000000001.lock"]
    );
    drop(held);
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!(
        (report.kept_alive, report.thawed, report.removed),
        (0, 1, 1)
    );
    assert!(hv.frozen().is_empty());
    assert!(frozen_names(&dir).is_empty());
}

#[test]
fn the_temporaries_and_locks_of_dead_runs_go_and_no_other_name_is_touched() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    for name in [
        "0000000000000001.frozen.new",
        "0000000000000001.lock",
        "0000000000000002.lock",
    ] {
        fs::write(dir.path().join(name), b"").unwrap();
    }
    let not_ours = [
        "last",
        "last.new",
        "notes",
        "0000000000000003.frozen~",
        "0000000000000003.frozen.bak",
        "0000000000000003.state",
        "00000000000000AB.frozen",
        "00000000000000AB.lock",
        "3.frozen",
        "zz.frozen",
        "0000000000000003.frozen.unreadable.old",
    ];
    for name in not_ours {
        fs::write(dir.path().join(name), b"keep").unwrap();
    }
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!(report.removed, 3);
    let mut kept: Vec<String> = not_ours.iter().map(|name| (*name).to_owned()).collect();
    kept.sort();
    assert_eq!(frozen_names(&dir), kept);
    for name in not_ours {
        assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"keep");
    }
}

#[test]
fn a_journal_with_no_machines_is_removed_and_a_folder_with_nothing_is_a_clean_sweep() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    assert_eq!(sweep(&state, &hv, Some(&[])).unwrap(), Report::default());
    fs::write(dir.path().join("0000000000000001.frozen"), b"").unwrap();
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!((report.thawed, report.failed), (0, 0));
    assert!(frozen_names(&dir).is_empty());
    assert_eq!(hv.frozen(), [uuid(0)]);
}

#[test]
fn a_folder_with_more_entries_than_it_can_have_is_not_swept() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    record(&state, 1, &[uuid(0)]);
    for n in 0..MAX_ENTRIES {
        fs::write(dir.path().join(format!("junk{n}")), b"").unwrap();
    }
    assert_eq!(sweep(&state, &hv, Some(&[])), Err(FsError::TooMany));
    assert_eq!(hv.frozen(), [uuid(0)]);
}

#[test]
fn the_report_is_counts_and_names_nothing() {
    let report = Report {
        thawed: 1,
        kept_alive: 2,
        failed: 3,
        unreadable_moved: 4,
        unreadable_kept: 5,
        unreadable_dropped: 6,
        removed: 7,
    };
    assert_eq!(
        report.to_string(),
        "thawed=1 kept_alive=2 failed=3 unreadable_moved=4 unreadable_kept=5 unreadable_dropped=6 removed=7"
    );
    assert!(!report.clean());
    assert!(Report::default().clean());
    assert!(
        !Report {
            failed: 1,
            ..Report::default()
        }
        .clean()
    );
    assert!(
        !Report {
            unreadable_kept: 1,
            ..Report::default()
        }
        .clean()
    );
    assert!(
        Report {
            thawed: 9,
            removed: 9,
            ..Report::default()
        }
        .clean()
    );
}

#[test]
fn a_run_whose_lock_cannot_be_asked_about_is_counted_as_failed_and_not_swept() {
    let (dir, state) = folder();
    let hv = libvirt(world(1));
    record(&state, 1, &[uuid(0)]);
    // The lock of the run is a folder: it cannot be asked about.
    fs::create_dir(dir.path().join("0000000000000001.lock")).unwrap();
    let report = sweep(&state, &hv, Some(&[])).unwrap();
    assert_eq!((report.failed, report.thawed), (1, 0));
    assert_eq!(hv.frozen(), [uuid(0)]);
}
