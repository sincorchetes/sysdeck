use super::Event::{
    ModeChanged, ModeSwitchedOff, ModesetFailed, Plugged, TestFailed, TestPassed, Unplugged,
};
use super::State::{Hdr, Refused, Sdr, Trying};
use super::*;

const ALL_STATES: [State; 5] = [
    Sdr,
    Trying,
    Hdr,
    Refused(Why::TestFailed),
    Refused(Why::ModesetFailed),
];
const ALL_EVENTS: [Event; 7] = [
    Plugged,
    TestPassed,
    TestFailed,
    ModesetFailed,
    Unplugged,
    ModeChanged,
    ModeSwitchedOff,
];

/// What only the state says: nothing to do.
fn quiet(state: State) -> Step {
    Step::to(state)
}

fn expected(state: State, event: Event, wanted: bool) -> Step {
    let refused = |why, put_back| Step::refused(why, put_back);
    match (state, event) {
        (_, Unplugged) => quiet(Sdr),
        (Trying | Hdr, ModeSwitchedOff) => Step::put_back(),
        (_, ModeSwitchedOff) => quiet(Sdr),
        (Refused(_), _) => quiet(state),
        (Sdr, Plugged | ModeChanged) if wanted => Step::trying(),
        (Sdr, _) => quiet(Sdr),
        (Trying, TestPassed) => quiet(Hdr),
        (Trying, TestFailed) => refused(Why::TestFailed, false),
        (Trying, ModesetFailed) => refused(Why::ModesetFailed, false),
        (Trying, _) => quiet(Trying),
        (Hdr, ModeChanged) if wanted => Step::trying(),
        (Hdr, ModeChanged) => Step::put_back(),
        (Hdr, ModesetFailed) => refused(Why::ModesetFailed, true),
        (Hdr, _) => quiet(Hdr),
    }
}

#[test]
fn every_state_and_every_event_does_what_the_table_says() {
    for state in ALL_STATES {
        for event in ALL_EVENTS {
            for wanted in [false, true] {
                assert_eq!(
                    step(state, event, wanted),
                    expected(state, event, wanted),
                    "{state:?} {event:?} wanted={wanted}"
                );
            }
        }
    }
}

#[test]
fn the_table_is_what_was_decided() {
    let tried = |step: Step| {
        (
            step.state,
            step.try_hdr,
            step.put_back_to_sdr,
            step.log_refusal,
        )
    };
    // (state, event, wanted, state after, tried, put back, refusal logged)
    let rows = [
        (Sdr, Plugged, true, Trying, true, false, None),
        (Sdr, Plugged, false, Sdr, false, false, None),
        (Sdr, ModeChanged, true, Trying, true, false, None),
        (Sdr, TestPassed, true, Sdr, false, false, None),
        (Trying, TestPassed, true, Hdr, false, false, None),
        (
            Trying,
            TestFailed,
            true,
            Refused(Why::TestFailed),
            false,
            false,
            Some(Why::TestFailed),
        ),
        (
            Trying,
            ModesetFailed,
            true,
            Refused(Why::ModesetFailed),
            false,
            false,
            Some(Why::ModesetFailed),
        ),
        (Trying, Plugged, true, Trying, false, false, None),
        (Trying, ModeSwitchedOff, true, Sdr, false, true, None),
        (Hdr, ModeChanged, true, Trying, true, false, None),
        (Hdr, ModeChanged, false, Sdr, false, true, None),
        (
            Hdr,
            ModesetFailed,
            true,
            Refused(Why::ModesetFailed),
            false,
            true,
            Some(Why::ModesetFailed),
        ),
        (Hdr, ModeSwitchedOff, true, Sdr, false, true, None),
        (Hdr, Unplugged, true, Sdr, false, false, None),
        (
            Refused(Why::TestFailed),
            Plugged,
            true,
            Refused(Why::TestFailed),
            false,
            false,
            None,
        ),
        (
            Refused(Why::TestFailed),
            ModeChanged,
            true,
            Refused(Why::TestFailed),
            false,
            false,
            None,
        ),
        (
            Refused(Why::TestFailed),
            Unplugged,
            true,
            Sdr,
            false,
            false,
            None,
        ),
        (
            Refused(Why::ModesetFailed),
            ModeSwitchedOff,
            true,
            Sdr,
            false,
            false,
            None,
        ),
    ];
    for (state, event, wanted, after, try_hdr, put_back, refusal) in rows {
        assert_eq!(
            tried(step(state, event, wanted)),
            (after, try_hdr, put_back, refusal),
            "{state:?} {event:?} wanted={wanted}"
        );
    }
}

#[test]
fn a_refusal_stays_until_the_monitor_is_unplugged_and_a_replug_may_try_again() {
    let mut state = step(Sdr, Plugged, true).state;
    state = step(state, TestFailed, true).state;
    for event in [Plugged, ModeChanged, TestPassed, TestFailed, ModesetFailed] {
        let next = step(state, event, true);
        assert_eq!(next, Step::to(state), "{event:?}");
    }
    state = step(state, Unplugged, true).state;
    assert_eq!(state, Sdr);
    assert!(step(state, Plugged, true).try_hdr);
}

#[test]
fn hdr_is_tried_only_when_it_is_wanted_and_never_from_a_refusal() {
    for state in ALL_STATES {
        for event in ALL_EVENTS {
            let unwanted = step(state, event, false);
            assert!(!unwanted.try_hdr, "{state:?} {event:?} unwanted");
            let wanted = step(state, event, true);
            if wanted.try_hdr {
                assert!(matches!(state, Sdr | Hdr), "{state:?} {event:?}");
                assert_eq!(wanted.state, Trying);
            }
        }
    }
}

#[test]
fn only_a_refusal_is_logged_and_the_default_state_is_sdr() {
    for state in ALL_STATES {
        for event in ALL_EVENTS {
            let next = step(state, event, true);
            assert_eq!(
                next.log_refusal.is_some(),
                matches!(next.state, Refused(_)) && !matches!(state, Refused(_)),
                "{state:?} {event:?}"
            );
        }
    }
    assert_eq!(State::default(), Sdr);
}
