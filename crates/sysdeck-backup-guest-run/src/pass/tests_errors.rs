#![allow(clippy::unwrap_used)]

//! What each answer of libvirt to a freeze and to a thaw does to the pass.

use sysdeck_backup_guest::Skipped;
use sysdeck_libvirt::{GuestFault, HvError, Unavailable};

use super::tests::{
    ABORT, CONTINUE, Rig, Scripted, all, begin, frozen_now, journal, lock_is_free, outcome, record,
    rig, uuid,
};
use super::*;
use crate::clock::FakeClock;

type Open<'a> = Pass<'a, Scripted, FakeClock>;

/// Two machines, the first frozen well and the second failing with `error`, whose policy is `policy`.
/// `check` looks at the pass **while it is alive** (a pass that is dropped open thaws).
fn second_fails<R>(
    error: HvError,
    policy: OnAgentFailure,
    check: impl FnOnce(&Rig, &Open<'_>) -> R,
) -> R {
    let rig = rig(2);
    rig.libvirt.fail_freeze(uuid(1), &[error]);
    let mut wanted = all(2, CONTINUE);
    wanted[1].on_agent_failure = policy;
    let pass = begin(&rig, wanted).unwrap();
    check(&rig, &pass)
}

const FROZEN: Outcome = Outcome::Frozen { partial: false };

fn outcomes(pass: &Open<'_>) -> Vec<Outcome> {
    pass.outcomes()
        .iter()
        .map(|(_, outcome)| *outcome)
        .collect()
}

#[test]
fn a_machine_that_is_not_running_when_it_is_asked_is_skipped_and_nothing_is_thawed() {
    for policy in [CONTINUE, ABORT] {
        second_fails(
            HvError::Guest(GuestFault::NotRunning),
            policy,
            |rig, pass| {
                assert_eq!(pass.verdict(), &Verdict::Ready { frozen: 1 });
                assert_eq!(
                    outcomes(pass),
                    [FROZEN, Outcome::Skipped(Skipped::NotRunning)]
                );
                assert_eq!(rig.libvirt.calls(), ["freeze 0", "freeze 1"]);
                assert_eq!(journal(rig).unwrap(), format!("frozen={}\n", uuid(0)));
            },
        );
    }
}

#[test]
fn what_was_not_sent_is_the_policy_of_the_machine_and_is_never_thawed() {
    for (error, why) in [
        (HvError::NotFound, Why::Missing),
        (
            HvError::Guest(GuestFault::AgentUnavailable),
            Why::AgentUnavailable,
        ),
        (HvError::Denied, Why::Failed),
    ] {
        second_fails(error.clone(), CONTINUE, |rig, pass| {
            assert_eq!(pass.verdict(), &Verdict::Ready { frozen: 1 }, "{error:?}");
            assert_eq!(outcome(pass, 1), Outcome::CrashConsistent(why), "{error:?}");
            assert_eq!(rig.libvirt.calls(), ["freeze 0", "freeze 1"], "{error:?}");
            assert_eq!(journal(rig).unwrap(), format!("frozen={}\n", uuid(0)));
        });
        second_fails(error.clone(), ABORT, |rig, pass| {
            assert_eq!(
                pass.verdict(),
                &Verdict::Abort(vec![(uuid(1), why)]),
                "{error:?}"
            );
            // The one that was frozen is thawed, says nothing of today, and nothing is left held.
            assert_eq!(
                rig.libvirt.calls(),
                ["freeze 0", "freeze 1", "thaw 0"],
                "{error:?}"
            );
            assert_eq!(
                outcomes(pass),
                [UNTOUCHED, Outcome::Aborted(why)],
                "{error:?}"
            );
            assert!(frozen_now(rig).is_empty());
            assert_eq!(journal(rig), None);
            assert!(lock_is_free(rig), "{error:?}");
            assert_eq!(record(rig).machines.len(), 1);
        });
    }
}

#[test]
fn an_error_that_may_have_frozen_the_guest_is_thawed_at_once_and_then_it_is_the_policy() {
    for (error, why) in [
        (HvError::TimedOut, Why::TimedOut),
        (HvError::failed("the agent said no"), Why::Failed),
        (HvError::Malformed("x"), Why::Failed),
        (HvError::Unavailable(Unavailable::NotRunning), Why::Failed),
    ] {
        second_fails(error.clone(), CONTINUE, |rig, pass| {
            assert_eq!(pass.verdict(), &Verdict::Ready { frozen: 1 }, "{error:?}");
            assert_eq!(outcome(pass, 1), Outcome::CrashConsistent(why), "{error:?}");
            assert_eq!(
                rig.libvirt.calls(),
                ["freeze 0", "freeze 1", "thaw 1"],
                "{error:?}"
            );
            assert_eq!(journal(rig).unwrap(), format!("frozen={}\n", uuid(0)));
        });
        second_fails(error.clone(), ABORT, |rig, pass| {
            assert_eq!(
                pass.verdict(),
                &Verdict::Abort(vec![(uuid(1), why)]),
                "{error:?}"
            );
            assert_eq!(
                rig.libvirt.calls(),
                ["freeze 0", "freeze 1", "thaw 1", "thaw 0"],
                "{error:?}"
            );
        });
    }
}

#[test]
fn a_thaw_that_fails_three_times_leaves_the_machine_in_the_journal_and_says_so() {
    for policy in [CONTINUE, ABORT] {
        let rig = rig(2);
        rig.libvirt.fail_freeze(uuid(1), &[HvError::TimedOut]);
        rig.libvirt.fail_thaw(
            uuid(1),
            &[HvError::TimedOut, HvError::TimedOut, HvError::TimedOut],
        );
        let mut wanted = all(2, CONTINUE);
        wanted[1].on_agent_failure = policy;
        let before = rig.clock.now_ms();
        let mut pass = begin(&rig, wanted).unwrap();
        // With the policy to stop, the machine that was frozen well is thawed too.
        let mut expected = vec!["freeze 0", "freeze 1", "thaw 1", "thaw 1", "thaw 1"];
        if policy == ABORT {
            expected.push("thaw 0");
        }
        assert_eq!(rig.libvirt.calls(), expected);
        // Three tries, a second between each: two pauses.
        assert_eq!(rig.clock.now_ms() - before, 2 * THAW_PAUSE_MS);
        assert_eq!(outcome(&pass, 1), Outcome::ThawFailed);
        if policy == ABORT {
            assert_eq!(
                pass.verdict(),
                &Verdict::Abort(vec![(uuid(1), Why::TimedOut)])
            );
            assert!(!pass.is_open());
        } else {
            pass.finish(Ended::Thawed);
        }
        // What may still be frozen stays named, for the sweep.
        assert_eq!(journal(&rig).unwrap(), format!("frozen={}\n", uuid(1)));
        let said = record(&rig);
        assert!(said.needs_attention());
        assert!(
            said.machines
                .iter()
                .any(|(who, o, _)| *who == uuid(1) && *o == Outcome::ThawFailed)
        );
        drop(pass);
        assert!(lock_is_free(&rig));
    }
}

#[test]
fn a_thaw_that_fails_and_then_works_is_a_thaw_and_costs_only_the_pauses() {
    let rig = rig(1);
    rig.libvirt.fail_thaw(
        uuid(0),
        &[
            HvError::TimedOut,
            HvError::Guest(GuestFault::AgentUnavailable),
        ],
    );
    let mut pass = begin(&rig, all(1, CONTINUE)).unwrap();
    let before = rig.clock.now_ms();
    pass.finish(Ended::Thawed);
    assert_eq!(
        rig.libvirt.calls(),
        ["freeze 0", "thaw 0", "thaw 0", "thaw 0"]
    );
    assert_eq!(rig.clock.now_ms() - before, 2 * THAW_PAUSE_MS);
    assert_eq!(pass.outcomes()[0].1, FROZEN);
    assert_eq!(journal(&rig), None);
    assert!(!record(&rig).needs_attention());
}

#[test]
fn a_thaw_that_finds_no_guest_or_no_machine_is_done_at_the_first_try() {
    for error in [HvError::Guest(GuestFault::NotRunning), HvError::NotFound] {
        let rig = rig(1);
        rig.libvirt.fail_thaw(uuid(0), &[error]);
        let mut pass = begin(&rig, all(1, CONTINUE)).unwrap();
        pass.finish(Ended::Thawed);
        assert_eq!(rig.libvirt.calls(), ["freeze 0", "thaw 0"]);
        assert_eq!(pass.outcomes()[0].1, FROZEN);
        assert_eq!(journal(&rig), None);
    }
}

#[test]
fn the_machines_that_failed_to_thaw_at_the_end_are_the_only_ones_left_in_the_journal() {
    let rig = rig(2);
    rig.libvirt.fail_thaw(
        uuid(1),
        &[HvError::TimedOut, HvError::TimedOut, HvError::TimedOut],
    );
    let mut pass = begin(&rig, all(2, CONTINUE)).unwrap();
    pass.finish(Ended::Deadline);
    assert_eq!(journal(&rig).unwrap(), format!("frozen={}\n", uuid(1)));
    let said = record(&rig);
    assert_eq!(said.machines[0].1, Outcome::CrashConsistent(Why::TimedOut));
    assert_eq!(said.machines[1].1, Outcome::ThawFailed);
}
