//! What a killed run left: found by what the snapshot says of itself and by the names of the mounts,
//! given back only if its run is not alive, and nothing of anybody else touched.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;

use common::*;
use sysdeck_backup_btrfs::{FakeBtrfs, Kept, SweepReport, Sweeper};
use sysdeck_backup_snap::{FakeLive, FsUuid, RunId, RunnerError};

const GUARD: u64 = 0x99;

fn at(run: u64) -> PathBuf {
    PathBuf::from(format!("{RUN_DIR}/{run:016x}"))
}

fn top_of(run: u64) -> PathBuf {
    PathBuf::from(format!("{RUN_DIR}/{run:016x}-top"))
}

fn sweep(btrfs: &mut FakeBtrfs, live: &mut FakeLive, systems: &[&str]) -> SweepReport {
    let systems: Vec<FsUuid> = systems.iter().map(|s| FsUuid::new(s).unwrap()).collect();
    Sweeper {
        runner: btrfs,
        liveness: live,
        run_dir: PathBuf::from(RUN_DIR),
        guard: RunId::new(GUARD),
    }
    .sweep(&systems)
}

/// A file system that has one thing of ours that a killed run left, with everything it had.
fn left(run: u64, id: u64) -> FakeBtrfs {
    let mut btrfs = btrfs();
    btrfs.plant(&snap_ref(run, id), Some(&at(run)), Some(&top_of(run)));
    btrfs
}

#[test]
fn what_a_killed_run_left_is_given_back_in_the_order_that_works() {
    let mut btrfs = left(0xab, 259);
    let report = sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert_eq!(report.removed, 1);
    assert_eq!(
        report.unmounted, 2,
        "the mount of the snapshot and the top level of the run"
    );
    assert!(report.is_clean(), "{report:?}");
    assert!(btrfs.snapshots().is_empty() && btrfs.mounts().is_empty());
    assert_eq!(
        steps(&btrfs),
        [
            "mounted",
            "unmount",
            "mount_top",
            "ours",
            "destroy",
            "unmount",
            "unmount"
        ],
        "the mount of the snapshot first, then the snapshot through a top level of the sweep, and the top level of the run last"
    );
}

#[test]
fn a_run_that_is_alive_is_left_alone_and_so_is_one_that_cannot_be_told() {
    for (live, why) in [(alive(&[0xab]), Kept::Alive), (broken(), Kept::Unknown)] {
        let mut btrfs = left(0xab, 259);
        let mut live = live;
        let report = sweep(&mut btrfs, &mut live, &[FS]);
        assert_eq!(report.removed, 0);
        assert!(
            report
                .kept
                .iter()
                .all(|(run, kept)| *run == RunId::new(0xab) && *kept == why),
            "{report:?}"
        );
        assert!(!report.is_clean());
        assert_eq!(btrfs.snapshots().len(), 1);
        assert!(btrfs.mounts().contains(&&at(0xab)) && btrfs.mounts().contains(&&top_of(0xab)));
    }
}

#[test]
fn the_sweep_has_its_own_top_level_and_gives_it_back() {
    let mut btrfs = left(0xab, 259);
    sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert!(
        btrfs
            .log
            .iter()
            .any(|l| l.starts_with(&format!("mount_top {FS} {RUN_DIR}/{GUARD:016x}-top"))),
        "{:?}",
        btrfs.log
    );
    assert!(!btrfs.mounts().contains(&&top_of(GUARD)));
}

#[test]
fn a_snapshot_that_cannot_be_given_back_is_kept_and_says_why_and_the_next_sweep_takes_it() {
    let mut btrfs = left(0xab, 259);
    btrfs.fail("destroy", RunnerError::Busy);
    let report = sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert_eq!(report.removed, 0);
    assert!(
        report
            .kept
            .contains(&(RunId::new(0xab), Kept::Left(RunnerError::Busy))),
        "{report:?}"
    );
    btrfs.heal("destroy");
    let again = sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert_eq!((again.removed, again.is_clean()), (1, true));
}

#[test]
fn a_snapshot_that_is_gone_when_it_is_destroyed_counts_as_removed() {
    let mut btrfs = left(0xab, 259);
    btrfs.vanish_at("ours", 1);
    let report = sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert_eq!(report.removed, 0, "it was not there when it was listed");
    assert!(report.is_clean());
}

#[test]
fn a_top_level_that_a_run_left_alone_is_let_go_when_the_run_is_dead() {
    let mut btrfs = btrfs();
    btrfs.plant_top(&fs(), &top_of(0xab));
    let report = sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert_eq!((report.removed, report.unmounted), (0, 1));
    assert!(btrfs.mounts().is_empty());
    let mut busy = self::btrfs();
    busy.plant_top(&fs(), &top_of(0xab));
    let report = sweep(&mut busy, &mut alive(&[0xab]), &[FS]);
    assert_eq!(report.kept, [(RunId::new(0xab), Kept::Alive)]);
    assert_eq!(busy.mounts(), [&top_of(0xab)]);
}

#[test]
fn only_the_file_systems_of_the_list_are_looked_at_and_one_that_cannot_be_read_does_not_hide_the_rest()
 {
    let other = "11111111-2222-3333-4444-555555555555";
    let mut btrfs = left(0xab, 259);
    let report = sweep(&mut btrfs, &mut FakeLive::default(), &[other, FS]);
    assert_eq!(report.unread, 1, "the file system that is not there");
    assert_eq!(report.removed, 1);
    assert!(!report.is_clean());
    let mut untouched = left(0xab, 259);
    let report = sweep(&mut untouched, &mut FakeLive::default(), &[]);
    assert_eq!(report.removed, 0);
    assert_eq!(
        untouched.snapshots().len(),
        1,
        "a file system that is not on the list is not read"
    );
    let mut broken = left(0xab, 259);
    broken.fail("ours", RunnerError::Failed);
    let report = sweep(&mut broken, &mut FakeLive::default(), &[FS]);
    assert_eq!((report.unread, report.removed), (1, 0));
}

#[test]
fn what_is_not_ours_is_not_read_and_not_touched() {
    let mut btrfs = left(0xab, 259);
    btrfs.plant_foreign("a/foreign");
    btrfs.plant_top(&fs(), &PathBuf::from("/mnt/somebody-elses"));
    btrfs.plant_top(&fs(), &PathBuf::from(format!("{RUN_DIR}/not-a-run-top")));
    sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert!(btrfs.foreign().contains("a/foreign"));
    assert!(
        btrfs
            .mounts()
            .contains(&&PathBuf::from("/mnt/somebody-elses"))
    );
    assert!(
        btrfs
            .mounts()
            .contains(&&PathBuf::from(format!("{RUN_DIR}/not-a-run-top")))
    );
}

#[test]
fn a_mount_that_cannot_be_listed_leaves_the_snapshots_to_be_swept_all_the_same() {
    let mut btrfs = left(0xab, 259);
    btrfs.fail("mounted", RunnerError::Failed);
    let report = sweep(&mut btrfs, &mut FakeLive::default(), &[FS]);
    assert_eq!(
        report.removed, 0,
        "the snapshot is mounted and cannot be destroyed"
    );
    assert_eq!(btrfs.snapshots().len(), 1);
}

fn alive(runs: &[u64]) -> FakeLive {
    let mut live = FakeLive::default();
    live.alive = runs.iter().map(|r| RunId::new(*r)).collect();
    live
}

/// A lock that cannot be asked about.
fn broken() -> FakeLive {
    let mut live = FakeLive::default();
    live.broken = true;
    live
}
