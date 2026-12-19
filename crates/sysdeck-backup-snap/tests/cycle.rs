#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_snap::*;

#[test]
fn a_run_that_goes_well_ends_done_with_nothing_left() {
    for layer in [Layer::Classic, Layer::Thin] {
        let mut world = World::new(layer);
        let report = world.run();
        assert_eq!(report.end, State::Done, "{layer:?}");
        assert_eq!(report.cause, None);
        assert!(world.journal.entries.is_empty());
        world.assert_honest(&report);
        let at = world.capture.seen.clone().unwrap();
        assert_eq!(at.to_str(), Some("/run/sysdeck-backup/00000000000000ab"));
    }
}

#[test]
fn the_order_of_the_calls_is_check_pin_make_pin_mount_copy_check_and_give_back() {
    use Step::*;
    let mut world = World::new(Layer::Classic);
    world.run();
    let expected = [
        Inspect, Inspect, Create, Inspect, Mount, Usage, Usage, Usage, Usage, Unmount, Remove,
    ];
    assert_eq!(world.runner.calls, expected);
    let mut thin = World::new(Layer::Thin);
    thin.run();
    assert_eq!(thin.runner.calls[2..5], [Create, Activate, Inspect]);
}

#[test]
fn a_failure_at_any_step_leaves_no_snapshot_or_mount_unless_the_report_names_it() {
    use Step::*;
    for layer in [Layer::Classic, Layer::Thin] {
        for step in [
            Inspect, Create, Activate, Mount, Usage, Unmount, Remove, Journal,
        ] {
            for why in [
                RunnerError::Failed,
                RunnerError::TimedOut,
                RunnerError::Busy,
            ] {
                let mut world = World::new(layer);
                if step == Journal {
                    world.journal.broken = true;
                } else {
                    world.runner.fail(step, why);
                }
                let report = world.run();
                world.assert_honest(&report);
                let reached = world.runner.calls.contains(&step) || step == Journal;
                if reached {
                    assert_ne!(report.end, State::Done, "{layer:?} {step:?} {why:?}");
                }
                if reached && matches!(step, Unmount | Remove) {
                    assert_eq!(report.end, State::Dirty, "{layer:?} {step:?}");
                }
            }
        }
    }
}

#[test]
fn a_failed_cleanup_does_not_hide_why_the_copy_failed_and_the_journal_keeps_what_is_left() {
    let mut world = World::new(Layer::Classic);
    world.capture.end = Err(CopyFailure::Failed);
    world.runner.fail(Step::Unmount, RunnerError::Busy);
    let report = world.run();
    assert_eq!(report.end, State::Dirty);
    assert_eq!(report.cause, Some(Cause::Copy(CopyFailure::Failed)));
    let kinds: Vec<_> = report.left.iter().map(|l| &l.resource).collect();
    assert!(
        matches!(kinds[..], [Resource::Mount(_), Resource::Snapshot(_)]),
        "{kinds:?}"
    );
    let kept = world.journal.entries.get(&RunId::new(0xab)).unwrap();
    assert!(kept.mount.is_some());
    assert_eq!(kept.snapshot.run(), RunId::new(0xab));
}

#[test]
fn a_snapshot_that_cannot_be_removed_stays_in_the_journal_without_a_mount() {
    let mut world = World::new(Layer::Classic);
    world.runner.fail(Step::Remove, RunnerError::TimedOut);
    let report = world.run();
    assert_eq!(report.end, State::Dirty);
    assert_eq!(report.cause, None);
    assert_eq!(report.left.len(), 1);
    assert_eq!(
        world.journal.entries.get(&RunId::new(0xab)).unwrap().mount,
        None
    );
}

#[test]
fn a_journal_that_cannot_be_written_stops_the_run_before_anything_is_made() {
    let mut world = World::new(Layer::Classic);
    world.journal.broken = true;
    let report = world.run();
    assert_eq!(
        report.cause,
        Some(Cause::Step(Step::Journal, RunnerError::Failed))
    );
    assert_eq!(report.end, State::Aborted);
    assert!(world.runner.calls.iter().all(|s| *s == Step::Inspect));
}

#[test]
fn the_pin_is_read_again_and_a_swapped_volume_stops_the_run() {
    for swap_after in [0, 1, 2] {
        let mut world = World::new(Layer::Classic);
        let mut other = origin(Layer::Classic);
        other.at.uuid = uuid(9);
        world.runner.swap = Some((swap_after, other));
        let report = world.run();
        assert_eq!(
            report.cause,
            Some(Cause::PinChanged),
            "swap after {swap_after}"
        );
        let reads = world
            .runner
            .calls
            .iter()
            .filter(|s| **s == Step::Inspect)
            .count();
        assert_eq!(
            reads,
            swap_after + 1,
            "it stops at the read that is not the pin"
        );
        assert_eq!(report.end, State::Aborted);
        world.assert_honest(&report);
    }
}

#[test]
fn the_space_rules_refuse_before_anything_is_made() {
    let mut classic = World::new(Layer::Classic);
    classic.runner.origin.vg_free = GIB;
    let report = classic.run();
    assert_eq!(report.cause, Some(Cause::Refused(Refusal::NoRoom)));
    assert!(classic.runner.calls.iter().all(|s| *s == Step::Inspect));
    assert!(classic.journal.entries.is_empty());
    let mut thin = World::new(Layer::Thin);
    thin.runner.origin.pool = Some(PoolUse {
        data: Tenths::percent(81),
        meta: Tenths::percent(5),
    });
    assert_eq!(thin.run().cause, Some(Cause::Refused(Refusal::PoolData)));
}

#[test]
fn space_that_grows_during_the_copy_stops_it_and_gives_the_snapshot_back() {
    let mut world = World::new(Layer::Thin);
    let pool = |data| {
        Usage::Thin(PoolUse {
            data: Tenths::percent(data),
            meta: Tenths::percent(5),
        })
    };
    world.runner.usage = [pool(50), pool(86), pool(93)].into();
    world.capture.ticks = 5;
    let report = world.run();
    assert_eq!(report.cause, Some(Cause::Space(Space::ThinData)));
    assert_eq!(report.end, State::Aborted);
    assert_eq!(report.warned, Some(Space::ThinData));
    world.assert_honest(&report);
}

#[test]
fn a_snapshot_that_became_invalid_is_a_failed_run_even_if_the_copy_said_ok() {
    let mut world = World::new(Layer::Classic);
    let calm = Usage::Classic {
        used: Tenths::percent(10),
        invalid: false,
    };
    let dropped = Usage::Classic {
        used: Tenths::percent(100),
        invalid: true,
    };
    world.capture.ticks = 1;
    world.runner.usage = [calm, dropped].into();
    let report = world.run();
    assert_eq!(report.cause, Some(Cause::Space(Space::Invalid)));
    assert_ne!(report.end, State::Done);
}

#[test]
fn a_copy_that_cannot_be_watched_is_stopped() {
    let mut world = World::new(Layer::Classic);
    world.runner.fail(Step::Usage, RunnerError::Failed);
    let report = world.run();
    assert_eq!(report.cause, Some(Cause::Space(Space::Unwatched)));
    world.assert_honest(&report);
}

#[test]
fn the_receipt_of_the_copy_reaches_the_report_and_a_failed_copy_has_none() {
    let id = Receipt::new(&"ab".repeat(32)).unwrap();
    let mut world = World::new(Layer::Classic);
    world.capture.end = Ok(Copied::Snapshot(id.clone()));
    let report = world.run();
    assert_eq!(
        (report.end, report.copied),
        (State::Done, Copied::Snapshot(id))
    );

    for failure in [
        CopyFailure::Incomplete,
        CopyFailure::Unreadable,
        CopyFailure::Busy,
        CopyFailure::Refused,
    ] {
        let mut world = World::new(Layer::Classic);
        world.capture.end = Err(failure);
        let report = world.run();
        assert_eq!(report.cause, Some(Cause::Copy(failure)));
        assert_eq!(report.copied, Copied::Nothing);
        assert_eq!(report.end, State::Aborted);
        world.assert_honest(&report);
    }
}
