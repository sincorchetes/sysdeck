#![allow(clippy::unwrap_used)]

//! The ordinary course of a pass: the journal before the call, the watchdog, how it ended, and the drop.

use super::tests::*;
use super::*;

#[test]
fn what_is_frozen_is_named_by_the_journal_before_each_call_and_thawed_when_the_cycle_says() {
    let rig = rig(2);
    let mut pass = begin(&rig, all(2, CONTINUE)).unwrap();
    assert_eq!(pass.verdict(), &Verdict::Ready { frozen: 2 });
    assert!(pass.is_open());
    assert_eq!(rig.libvirt.calls(), ["freeze 0", "freeze 1"]);
    let at_freeze = rig.libvirt.journal_at_freeze.lock().unwrap().clone();
    let (first, second) = (uuid(0).to_string(), uuid(1).to_string());
    assert_eq!(at_freeze[0], format!("frozen={first}\n"));
    assert_eq!(at_freeze[1], format!("frozen={first}\nfrozen={second}\n"));
    assert_eq!(frozen_now(&rig), [uuid(0), uuid(1)]);
    assert!(!lock_is_free(&rig));

    pass.finish(Ended::Thawed);
    assert!(!pass.record_failed());
    assert_eq!(
        rig.libvirt.calls(),
        ["freeze 0", "freeze 1", "thaw 0", "thaw 1"]
    );
    assert!(frozen_now(&rig).is_empty());
    assert_eq!(journal(&rig), None);
    assert!(!pass.is_open());
    assert_eq!(pass.deadline(), None);
    let said = record(&rig);
    assert_eq!(
        said.machines,
        [
            (uuid(0), Outcome::Frozen { partial: false }, 1_000_000),
            (uuid(1), Outcome::Frozen { partial: false }, 1_000_000)
        ]
    );
    drop(pass);
    assert!(lock_is_free(&rig));
}

#[test]
fn the_watchdog_is_thirty_seconds_after_the_first_freeze_and_a_finished_pass_has_none() {
    let rig = rig(1);
    rig.clock.advance(5_000);
    let mut pass = begin(&rig, all(1, CONTINUE)).unwrap();
    assert_eq!(pass.deadline(), Some(5_000 + HOLD_MS));
    pass.finish(Ended::Thawed);
    assert_eq!(pass.deadline(), None);
    pass.finish(Ended::Deadline);
    assert_eq!(rig.libvirt.calls(), ["freeze 0", "thaw 0"]);
    assert_eq!(
        record(&rig).machines[0].1,
        Outcome::Frozen { partial: false }
    );
}

#[test]
fn how_it_ended_is_what_the_record_says_of_a_machine_that_was_frozen() {
    for (ended, said) in [
        (Ended::Thawed, Outcome::Frozen { partial: false }),
        (Ended::Deadline, Outcome::CrashConsistent(Why::TimedOut)),
        (
            Ended::ConnectionClosed,
            Outcome::CrashConsistent(Why::Failed),
        ),
    ] {
        let rig = rig(1);
        let mut pass = begin(&rig, all(1, CONTINUE)).unwrap();
        pass.finish(ended);
        assert!(frozen_now(&rig).is_empty(), "{ended:?}");
        assert_eq!(record(&rig).machines[0].1, said, "{ended:?}");
    }
}

#[test]
fn a_pass_that_goes_away_open_thaws_and_one_that_is_closed_does_nothing() {
    let rig = rig(1);
    let pass = begin(&rig, all(1, CONTINUE)).unwrap();
    drop(pass);
    assert_eq!(rig.libvirt.calls(), ["freeze 0", "thaw 0"]);
    assert!(frozen_now(&rig).is_empty());
    assert_eq!(
        record(&rig).machines[0].1,
        Outcome::CrashConsistent(Why::Failed)
    );
    assert!(lock_is_free(&rig));

    let again = rig;
    let mut pass = begin(&again, all(1, CONTINUE)).unwrap();
    pass.finish(Ended::Thawed);
    let calls = again.libvirt.calls().len();
    drop(pass);
    assert_eq!(again.libvirt.calls().len(), calls);
}
