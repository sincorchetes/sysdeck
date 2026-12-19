#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::yard::*;
use common::*;
use sysdeck_backup_snap::*;

#[test]
fn a_run_that_was_killed_loses_its_mount_its_snapshot_and_its_journal() {
    let mut yard = Yard::new();
    yard.killed_run(1);
    let report = yard.sweep().unwrap();
    assert_eq!(report.unmounted, [mount_of(1)]);
    assert_eq!(report.removed.len(), 1);
    assert!(report.is_clean());
    assert_eq!(report.journals_cleared, 1);
    assert!(yard.runner.snapshots().is_empty() && yard.runner.mounts().is_empty());
    assert!(yard.journal.entries.is_empty());
}

#[test]
fn after_a_reboot_there_is_no_journal_and_the_name_and_the_tag_are_enough() {
    let mut yard = Yard::new();
    yard.runner.seed(&ours(2), true, None);
    let report = yard.sweep().unwrap();
    assert_eq!(report.removed.len(), 1);
    assert_eq!(report.journals_cleared, 0);
    assert!(yard.runner.snapshots().is_empty());
}

#[test]
fn what_a_dirty_run_left_is_taken_when_the_cause_is_gone() {
    let mut world = World::new(Layer::Classic);
    world.runner.fail(Step::Unmount, RunnerError::Busy);
    let report = world.run();
    assert_eq!(report.end, State::Dirty);
    world.runner.heal(Step::Unmount);
    let mut journal = world.journal;
    let mut live = FakeLive::default();
    let config = config();
    let swept = Sweeper {
        config: &config,
        runner: &mut world.runner,
        journal: &mut journal,
        live: &mut live,
    }
    .sweep()
    .unwrap();
    assert!(swept.is_clean(), "{swept:?}");
    assert!(world.runner.snapshots().is_empty() && world.runner.mounts().is_empty());
    assert!(journal.entries.is_empty());
}

#[test]
fn nothing_that_is_not_ours_is_removed_and_the_lookalikes_are_shown() {
    let mut yard = Yard::new();
    yard.runner.seed("data-snap", false, None);
    yard.runner.seed("backup-by-hand", true, None);
    yard.runner.seed(&ours(3), false, None);
    yard.runner.seed("sysdeck-bak-mine", false, None);
    let report = yard.sweep().unwrap();
    assert!(report.removed.is_empty() && report.is_clean());
    let shown: Vec<_> = report.lookalikes.iter().map(|n| n.as_str()).collect();
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert!(!shown.contains(&"data-snap"));
    assert_eq!(yard.runner.snapshots().len(), 4);
}

#[test]
fn a_run_that_is_alive_or_that_cannot_be_asked_about_is_left_alone() {
    for broken in [false, true] {
        let mut yard = Yard::new();
        yard.killed_run(4);
        yard.live.alive.insert(RunId::new(4));
        yard.live.broken = broken;
        let report = yard.sweep().unwrap();
        let why = if broken { Kept::Unknown } else { Kept::Live };
        assert_eq!(report.kept.len(), 1);
        assert_eq!(report.kept[0].1, why);
        assert!(report.removed.is_empty() && report.unmounted.is_empty());
        assert_eq!(yard.runner.snapshots().len(), 1);
        assert_eq!(yard.runner.mounts().len(), 1);
        assert_eq!(yard.journal.entries.len(), 1, "its journal stays too");
    }
}

#[test]
fn a_mount_that_is_not_where_a_run_of_ours_mounts_is_not_ours_to_unmount() {
    let mut yard = Yard::new();
    for at in ["/mnt/restore", "/run/sysdeck-backup/00000000000000ff"] {
        yard.runner.seed(&ours(5), true, Some(Path::new(at)));
        let report = yard.sweep().unwrap();
        assert_eq!(
            report.kept,
            [(
                SnapshotName::parse(&ours(5)).unwrap(),
                Kept::MountedElsewhere
            )]
        );
        assert_eq!(yard.runner.mounts().len(), 1, "{at}");
        yard.runner.unmount(Path::new(at)).unwrap();
        yard.runner.seed(&ours(5), true, None);
        let report = yard.sweep().unwrap();
        assert_eq!(report.removed.len(), 1);
    }
}

#[test]
fn a_volume_that_is_replaced_between_the_list_and_the_removal_is_not_removed() {
    let mut yard = Yard::new();
    yard.runner.seed(&ours(6), true, None);
    yard.runner.replace_when_found(&ours(6));
    let report = yard.sweep().unwrap();
    assert!(report.removed.is_empty());
    assert_eq!(report.kept[0].1, Kept::Changed);
    assert_eq!(yard.runner.snapshots().len(), 1);
    let again = yard.sweep().unwrap();
    assert_eq!(
        again.removed.len(),
        1,
        "the next sweep reads it as it is now"
    );
}

#[test]
fn a_run_that_starts_between_the_list_and_the_removal_is_not_swept() {
    let mut yard = Yard::new();
    yard.runner.seed(&ours(7), true, None);
    yard.live.wake = Some((1, RunId::new(7)));
    let report = yard.sweep().unwrap();
    assert_eq!(report.kept[0].1, Kept::Live);
    assert!(report.removed.is_empty());
    assert_eq!(yard.runner.snapshots().len(), 1);
    assert!(
        yard.runner.calls.contains(&Step::Find),
        "it was read again, then asked again"
    );
    assert!(!yard.runner.calls.contains(&Step::Remove));
}

#[test]
fn a_failing_step_never_removes_anything_else_and_is_reported() {
    for (step, resource_is_mount) in [
        (Step::Unmount, true),
        (Step::Find, false),
        (Step::Remove, false),
    ] {
        let mut yard = Yard::new();
        yard.killed_run(8);
        yard.runner.seed("data-snap", false, None);
        yard.runner.fail(step, RunnerError::TimedOut);
        let report = yard.sweep().unwrap();
        assert!(report.removed.is_empty(), "{step:?}");
        assert_eq!(report.failed.len(), 1, "{step:?}");
        assert_eq!(report.failed[0].why, RunnerError::TimedOut);
        assert_eq!(
            matches!(report.failed[0].resource, Resource::Mount(_)),
            resource_is_mount
        );
        assert!(yard.runner.snapshots().contains(&"data-snap".to_owned()));
        assert_eq!(yard.journal.entries.len(), 1, "what is left stays named");
        assert!(!report.is_clean());
    }
}

#[test]
fn when_the_volumes_cannot_be_listed_nothing_is_touched() {
    let mut yard = Yard::new();
    yard.killed_run(9);
    yard.runner.fail(Step::List, RunnerError::Failed);
    assert_eq!(
        yard.sweep(),
        Err(SweepError::Inventory(RunnerError::Failed))
    );
    assert_eq!(yard.runner.snapshots().len(), 1);
    assert_eq!(yard.runner.mounts().len(), 1);
    assert_eq!(yard.journal.entries.len(), 1);
}

#[test]
fn a_second_sweep_has_nothing_to_do() {
    let mut yard = Yard::new();
    yard.killed_run(14);
    yard.sweep().unwrap();
    let again = yard.sweep().unwrap();
    assert_eq!(again, SweepReport::default());
}
