//! A run on a Btrfs subvolume through the two classes of Btrfs, which here are the real server with a
//! Btrfs in memory behind a real socket, as the cycle tests do for LVM and ZFS.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod btrfs_machine;
mod common;

use btrfs_machine::{FS, HOME, Machine, guard, on_subvolume, subvolume};
use common::{NOW, name};
use sysdeck_backup_btrfs::Change;
use sysdeck_backup_cycle::{btrfs_summary, succeeded, sweep_btrfs};
use sysdeck_backup_snap::{CopyFailure, RunnerError, Source, State};
use sysdeck_backup_wire::CycleRequest;

fn listed() -> String {
    format!("btrfs:{FS}/@home /home\n")
}

#[test]
fn a_run_on_a_subvolume_begins_says_so_ends_and_leaves_nothing() {
    let machine = Machine::new(&listed());
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!(said, "OK run=00000000000000ab\nEND state=done copied=0\n");
    assert!(succeeded(&ran));
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(machine.state_files(), 0, "no lock remains");
    let log = machine.log();
    assert!(log[0].starts_with("mount_top "), "{log:?}");
    assert!(log[1].starts_with("inspect @home"), "{log:?}");
    assert!(
        log[2].starts_with("unmount "),
        "the top is given back after the pin: {log:?}"
    );
    assert!(log.iter().any(|l| l.starts_with("create ")), "{log:?}");
}

#[test]
fn the_run_gives_back_the_mount_then_the_snapshot_then_the_top() {
    let machine = Machine::new(&listed());
    machine.run(&on_subvolume(), 0xab);
    let log = machine.log();
    let at = |prefix: &str| log.iter().rposition(|l| l.starts_with(prefix)).unwrap();
    let last_unmounts: Vec<&String> = log.iter().filter(|l| l.starts_with("unmount ")).collect();
    // The top is let go after the pin, and again before the copy (finding A-32).
    assert!(last_unmounts[1].ends_with("-top"), "{log:?}");
    assert!(last_unmounts[2].ends_with("00000000000000ab"), "{log:?}");
    assert!(last_unmounts[3].ends_with("-top"), "{log:?}");
    assert!(at("unmount ") > at("destroy "), "{log:?}");
    assert!(at("destroy ") > at("mount_snapshot "), "{log:?}");
}

#[test]
fn a_subvolume_that_is_not_on_the_list_is_refused_before_anything_is_asked_of_the_classes() {
    let machine = Machine::new(&format!("btrfs:{FS}/@other\nvg0/data\nzfs:tank/home\n"));
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!((said.as_str(), succeeded(&ran)), ("ERR refused\n", false));
    assert_eq!(machine.steps(), 0);
    assert_eq!(machine.state_files(), 0, "not even a lock was made");
}

#[test]
fn a_volume_or_a_dataset_is_not_a_subvolume_and_the_list_of_the_three_kinds_is_read() {
    let machine = Machine::new(&format!("vg0/data\nzfs:tank/home\nbtrfs:{FS}/@home\n"));
    let lvm = CycleRequest::lvm(&name("vg0"), &name("data"));
    // The classes of LVM are not listening here: the run says so and Btrfs is not asked.
    assert_eq!(machine.run(&lvm, 0xab).1, "ERR failed\n");
    assert_eq!(machine.steps(), 0);
    assert!(succeeded(&machine.run(&on_subvolume(), 0xac).0));
}

#[test]
fn a_subvolume_that_is_not_there_is_refused_and_everything_is_given_back() {
    let machine = Machine::new(&format!("btrfs:{FS}/@gone\n"));
    let gone = CycleRequest {
        source: Source::parse(&format!("btrfs:{FS}/@gone")).unwrap(),
    };
    let (ran, said) = machine.run(&gone, 0xab);
    assert_eq!((said.as_str(), ran.is_none()), ("ERR refused\n", true));
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(machine.state_files(), 0);
}

#[test]
fn a_subvolume_that_cannot_be_read_is_a_failure_that_gives_its_top_and_its_lock_back() {
    let machine = Machine::new(&listed());
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("inspect", RunnerError::Failed);
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!((said.as_str(), ran.is_none()), ("ERR failed\n", true));
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(machine.state_files(), 0);
}

#[test]
fn a_top_level_that_cannot_be_mounted_or_let_go_after_the_pin_is_a_failure_before_the_run() {
    let machine = Machine::new(&listed());
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("mount_top", RunnerError::Failed);
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!((said.as_str(), ran.is_none()), ("ERR failed\n", true));
    machine.btrfs.lock().unwrap().heal("mount_top");
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("unmount", RunnerError::Busy);
    let (ran, said) = machine.run(&on_subvolume(), 0xac);
    assert_eq!((said.as_str(), ran.is_none()), ("ERR failed\n", true));
    assert!(!machine.log().iter().any(|l| l.starts_with("create ")));
    assert_eq!(machine.leftovers(), (0, 1), "the sweep takes the top");
    machine.btrfs.lock().unwrap().heal("unmount");
    let report = sweep_btrfs(&machine.paths, guard).unwrap().unwrap();
    assert_eq!((report.unmounted, report.is_clean()), (1, true));
    assert_eq!(machine.leftovers(), (0, 0));
}

#[test]
fn a_subvolume_made_again_after_the_pin_is_never_copied_nor_snapshotted() {
    let machine = Machine::new(&listed());
    machine.btrfs.lock().unwrap().change_at(
        "inspect",
        2,
        &btrfs_machine::fs(),
        &subvolume(),
        Change::Replaced,
    );
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!(
        said,
        "OK run=00000000000000ab\nEND state=aborted copied=0\n"
    );
    let ran = ran.unwrap();
    assert_eq!(
        (ran.end, ran.cause.as_deref()),
        (State::Aborted, Some("Changed"))
    );
    assert!(!machine.log().iter().any(|l| l.starts_with("create ")));
    assert_eq!(machine.leftovers(), (0, 0), "the top was given back");
}

#[test]
fn a_subvolume_made_again_while_the_snapshot_is_made_gives_the_snapshot_back_too() {
    let machine = Machine::new(&listed());
    machine.btrfs.lock().unwrap().change_at(
        "inspect",
        4,
        &btrfs_machine::fs(),
        &subvolume(),
        Change::Replaced,
    );
    let (ran, _) = machine.run(&on_subvolume(), 0xab);
    assert_eq!(ran.unwrap().end, State::Aborted);
    assert_eq!(machine.leftovers(), (0, 0));
    let log = machine.log();
    let destroy = log.iter().position(|l| l.starts_with("destroy ")).unwrap();
    let top = log.iter().rposition(|l| l.starts_with("unmount ")).unwrap();
    assert!(destroy < top, "the snapshot goes before the top: {log:?}");
}

#[test]
fn a_run_that_fails_halfway_gives_everything_back_and_says_aborted() {
    let machine = Machine::new(&listed());
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("mount_snapshot", RunnerError::Failed);
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!(
        said,
        "OK run=00000000000000ab\nEND state=aborted copied=0\n"
    );
    assert_eq!(ran.unwrap().end, State::Aborted);
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(machine.state_files(), 0);
}

#[test]
fn a_run_that_cannot_give_something_back_is_dirty_and_the_sweep_takes_it() {
    let machine = Machine::new(&listed());
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("destroy", RunnerError::Busy);
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!(said, "OK run=00000000000000ab\nEND state=dirty copied=0\n");
    assert_eq!(ran.unwrap().end, State::Dirty);
    assert_eq!(machine.leftovers().0, 1, "the snapshot is still there");
    machine.btrfs.lock().unwrap().heal("destroy");
    let report = sweep_btrfs(&machine.paths, guard).unwrap().unwrap();
    assert_eq!((report.removed, report.is_clean()), (1, true));
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(
        machine.state_files(),
        0,
        "the lock of the sweep is given back"
    );
}

#[test]
fn the_calendar_is_told_of_a_failed_run_under_the_file_of_the_subvolume() {
    let machine = Machine::new(&listed());
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("create", RunnerError::Failed);
    machine.run(&on_subvolume(), 0xab);
    let source = Source::parse(&format!("btrfs:{FS}/@home")).unwrap();
    let state = sysdeck_backup_state::read_of(&machine.paths.history, &source)
        .unwrap()
        .unwrap();
    assert_eq!(
        state.last,
        Some((NOW, sysdeck_backup_state::Outcome::Failed))
    );
    let names: Vec<String> = std::fs::read_dir(&machine.paths.history)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, [format!("btrfs={FS}~@home")]);
}

#[test]
fn a_repository_that_another_run_holds_is_busy_and_not_a_failure_of_the_backup() {
    let machine = Machine::new(&listed());
    let (ran, _) = machine.run_with(&on_subvolume(), 0xab, &mut Refuses(CopyFailure::Busy));
    assert_eq!(ran.unwrap().cause.as_deref(), Some("Copy(Busy)"));
    let source = Source::parse(&format!("btrfs:{FS}/@home")).unwrap();
    let state = sysdeck_backup_state::read_of(&machine.paths.history, &source)
        .unwrap()
        .unwrap();
    assert_eq!(state.last, Some((NOW, sysdeck_backup_state::Outcome::Busy)));
}

#[test]
fn a_run_that_copied_says_its_snapshot_and_tells_the_calendar_it_is_done() {
    let machine = Machine::new(&listed());
    let (ran, said) = machine.run_with(&on_subvolume(), 0xab, &mut btrfs_machine::Copies);
    assert_eq!(
        said,
        format!(
            "OK run=00000000000000ab\nEND state=done copied=1 snapshot={}\n",
            "a".repeat(64)
        )
    );
    assert!(succeeded(&ran));
    let source = Source::parse(&format!("btrfs:{FS}/@home")).unwrap();
    let state = sysdeck_backup_state::read_of(&machine.paths.history, &source)
        .unwrap()
        .unwrap();
    assert_eq!(state.ok, Some(NOW));
}

struct Refuses(CopyFailure);

impl sysdeck_backup_snap::Capture for Refuses {
    fn copy(
        &mut self,
        _from: &std::path::Path,
        _go_on: &mut dyn FnMut() -> bool,
    ) -> Result<sysdeck_backup_snap::Copied, CopyFailure> {
        Err(self.0)
    }
}

#[test]
fn the_summary_of_the_sweep_is_counts_and_nothing_from_the_system() {
    let machine = Machine::new(&listed());
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("destroy", RunnerError::Busy);
    machine.run(&on_subvolume(), 0xab);
    let report = sweep_btrfs(&machine.paths, guard).unwrap().unwrap();
    assert_eq!(
        btrfs_summary(&report),
        "btrfs removed=0 unmounted=0 kept=1 unread=0"
    );
    let _ = HOME;
}
