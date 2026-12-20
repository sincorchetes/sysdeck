//! The sweep: what a killed run left is given back, and only what is ours and not alive.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use sysdeck_backup_snap::{FakeLive, RunId, RunnerError, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{CanMount, FakeZfs, Inspection, Kept, SnapRef, Snapshot, Sweeper};

fn dataset(text: &str) -> ZfsName {
    ZfsName::new(text).unwrap()
}

fn plain() -> Inspection {
    Inspection {
        filesystem: true,
        guid: 1,
        available: 1 << 40,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    }
}

fn ours(dataset_name: &str, run: u64, guid: u64) -> SnapRef {
    let name = SnapshotName::new(1_800_000_000, RunId::new(run)).unwrap();
    SnapRef {
        snapshot: Snapshot::new(dataset(dataset_name), name),
        guid,
    }
}

fn at(run: u64) -> PathBuf {
    PathBuf::from(format!("/run/sysdeck-backup/{:016x}", run))
}

fn sweep(
    zfs: &mut FakeZfs,
    live: &mut FakeLive,
    datasets: &[&str],
) -> sysdeck_backup_zfs::SweepReport {
    let datasets: Vec<ZfsName> = datasets.iter().map(|d| dataset(d)).collect();
    Sweeper {
        runner: zfs,
        liveness: live,
        run_dir: PathBuf::from("/run/sysdeck-backup"),
    }
    .sweep(&datasets)
}

fn world() -> FakeZfs {
    FakeZfs::new()
        .with_dataset(&dataset("tank/home"), plain())
        .with_dataset(&dataset("tank/data"), plain())
}

#[test]
fn what_a_killed_run_left_is_given_back_in_the_order_that_works() {
    let mut zfs = world();
    let snap = ours("tank/home", 0xab, 7);
    zfs.plant(&snap, true, Some(&at(0xab)));
    let report = sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]);
    assert_eq!(
        (report.removed, report.kept.len(), report.unread),
        (1, 0, 0)
    );
    assert!(zfs.snapshots().is_empty() && zfs.mounts().is_empty());
    let steps: Vec<&str> = zfs
        .log
        .iter()
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    assert_eq!(steps, ["ours", "unmount", "release", "destroy"]);
}

#[test]
fn a_run_that_is_alive_is_left_alone_and_so_is_one_that_cannot_be_told() {
    let mut zfs = world();
    zfs.plant(&ours("tank/home", 0xab, 7), true, Some(&at(0xab)));
    zfs.plant(&ours("tank/home", 0xac, 8), true, None);
    let mut live = FakeLive::default();
    live.alive.insert(RunId::new(0xab));
    let report = sweep(&mut zfs, &mut live, &["tank/home"]);
    assert_eq!(report.removed, 1, "the one that is not alive");
    assert_eq!(report.kept.len(), 1);
    assert_eq!(report.kept[0].1, Kept::Alive);
    assert_eq!(zfs.snapshots().len(), 1);
    assert_eq!(
        zfs.mounts().len(),
        1,
        "what a run that goes holds is not touched"
    );
    let mut broken = FakeLive::default();
    broken.broken = true;
    let report = sweep(&mut zfs, &mut broken, &["tank/home"]);
    assert_eq!((report.removed, report.kept[0].1), (0, Kept::Unknown));
    assert_eq!(zfs.snapshots().len(), 1);
}

#[test]
fn a_snapshot_that_cannot_be_given_back_is_kept_and_says_why() {
    let mut zfs = world();
    zfs.plant(&ours("tank/home", 0xab, 7), true, None);
    zfs.fail("destroy", RunnerError::Busy);
    let report = sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]);
    assert_eq!(
        (report.removed, report.kept[0].1),
        (0, Kept::Left(RunnerError::Busy))
    );
    zfs.heal("destroy");
    let again = sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]);
    assert_eq!(again.removed, 1, "the next sweep takes it");
}

#[test]
fn a_snapshot_that_is_gone_when_it_is_destroyed_counts_as_removed() {
    let mut zfs = world();
    zfs.plant(&ours("tank/home", 0xab, 7), false, None);
    zfs.fail("destroy", RunnerError::Gone);
    assert_eq!(
        sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]).removed,
        1
    );
}

#[test]
fn only_the_datasets_of_the_list_are_looked_at_and_one_that_cannot_be_read_does_not_hide_the_rest()
{
    let mut zfs = world();
    zfs.plant(&ours("tank/home", 0xab, 7), false, None);
    zfs.plant(&ours("tank/data", 0xac, 8), false, None);
    zfs.plant(&ours("tank/other", 0xad, 9), false, None);
    let report = sweep(
        &mut zfs,
        &mut FakeLive::default(),
        &["tank/home", "tank/data"],
    );
    assert_eq!(report.removed, 2);
    assert_eq!(
        zfs.snapshots().len(),
        1,
        "the dataset that is not in the list is not touched"
    );
    assert_eq!(
        zfs.snapshots()[0].snapshot.dataset(),
        &dataset("tank/other")
    );
    zfs.plant(&ours("tank/home", 0xae, 10), false, None);
    zfs.fail("ours", RunnerError::Failed);
    let report = sweep(
        &mut zfs,
        &mut FakeLive::default(),
        &["tank/home", "tank/data"],
    );
    assert_eq!((report.removed, report.unread), (0, 2));
}

#[test]
fn the_snapshots_of_anybody_else_are_never_touched() {
    let mut zfs = world();
    zfs.plant_foreign("tank/home@daily");
    zfs.plant_foreign("tank/home@sysdeck-bak-lookalike");
    zfs.plant(&ours("tank/home", 0xab, 7), false, None);
    let before = zfs.foreign().clone();
    sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]);
    assert_eq!(*zfs.foreign(), before);
    assert!(
        zfs.log
            .iter()
            .all(|l| !l.contains("daily") && !l.contains("lookalike")),
        "{:?}",
        zfs.log
    );
}

#[test]
fn a_run_that_starts_while_the_sweep_goes_is_not_swept_from_under_it() {
    let mut zfs = world();
    zfs.plant(&ours("tank/home", 0xab, 7), true, Some(&at(0xab)));
    zfs.plant(&ours("tank/home", 0xac, 8), true, Some(&at(0xac)));
    let mut live = FakeLive::default();
    live.wake = Some((1, RunId::new(0xac)));
    let report = sweep(&mut zfs, &mut live, &["tank/home"]);
    assert_eq!(report.removed, 1);
    assert_eq!(report.kept.len(), 1);
    assert_eq!(report.kept[0].0.run(), RunId::new(0xac));
    assert_eq!(zfs.mounts(), [&at(0xac)]);
}

#[test]
fn a_sweep_is_clean_only_when_nothing_is_kept_and_every_dataset_was_read() {
    let mut zfs = world();
    zfs.plant(&ours("tank/home", 0xab, 7), false, None);
    let clean = sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]);
    assert!(clean.is_clean(), "{clean:?}");
    zfs.plant(&ours("tank/home", 0xcd, 8), false, None);
    zfs.fail("destroy", RunnerError::Busy);
    let kept = sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]);
    assert!(!kept.is_clean() && kept.unread == 0, "{kept:?}");
    zfs.heal("destroy");
    zfs.fail("ours", RunnerError::Failed);
    let unread = sweep(&mut zfs, &mut FakeLive::default(), &["tank/home"]);
    assert!(!unread.is_clean() && unread.kept.is_empty(), "{unread:?}");
}
