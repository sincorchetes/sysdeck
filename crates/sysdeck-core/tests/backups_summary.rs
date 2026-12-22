//! The summary of the system backups is numbers and nothing else, and what is not one is refused.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_core::backups::summary::{Health, MOST_SOURCES, Summary, SummaryError};

fn some() -> Summary {
    Summary {
        health: Health::Warn,
        running: true,
        oldest_good_seconds: Some(18_000),
        sources: 5,
        late: 2,
        failing: 1,
        offline: 1,
        never: 1,
    }
}

#[test]
fn what_is_said_is_read_back_as_it_was_for_each_state() {
    for health in [Health::None, Health::Ok, Health::Warn, Health::Error] {
        for running in [false, true] {
            for age in [None, Some(0), Some(u64::MAX)] {
                let summary = Summary {
                    health,
                    running,
                    oldest_good_seconds: age,
                    sources: if health == Health::None { 0 } else { 5 },
                    ..some()
                };
                let summary = Summary {
                    late: summary.late.min(summary.sources),
                    failing: summary.failing.min(summary.sources),
                    offline: summary.offline.min(summary.sources),
                    never: summary.never.min(summary.sources),
                    ..summary
                };
                assert_eq!(Summary::from_wire(summary.to_wire()), Ok(summary));
            }
        }
    }
    assert_eq!(
        Summary::from_wire(Summary::default().to_wire()),
        Ok(Summary::default())
    );
}

#[test]
fn the_order_of_the_states_is_the_order_of_how_bad_they_are() {
    assert!(Health::None < Health::Ok && Health::Ok < Health::Warn && Health::Warn < Health::Error);
}

#[test]
fn the_wire_is_the_numbers_in_their_order() {
    assert_eq!(some().to_wire(), (2, true, true, 18_000, 5, 2, 1, 1, 1));
    let none = Summary {
        oldest_good_seconds: None,
        ..some()
    };
    assert_eq!(none.to_wire(), (2, true, false, 0, 5, 2, 1, 1, 1));
}

#[test]
fn what_the_service_would_never_say_is_refused_and_nothing_else_is() {
    let good = some().to_wire();
    let with = |change: &dyn Fn(&mut sysdeck_core::backups::summary::Wire)| {
        let mut wire = good;
        change(&mut wire);
        Summary::from_wire(wire)
    };
    let refused = |why: &'static str| Err(SummaryError(why));
    assert_eq!(
        with(&|w| w.0 = 4),
        refused("a state that is not on the list")
    );
    assert_eq!(
        with(&|w| w.0 = 255),
        refused("a state that is not on the list")
    );
    assert_eq!(
        with(&|w| w.4 = MOST_SOURCES + 1),
        refused("more sources than a list may have")
    );
    assert!(with(&|w| w.4 = MOST_SOURCES).is_ok());
    for place in 5..=8 {
        let over = |w: &mut sysdeck_core::backups::summary::Wire| match place {
            5 => w.5 = w.4 + 1,
            6 => w.6 = w.4 + 1,
            7 => w.7 = w.4 + 1,
            _ => w.8 = w.4 + 1,
        };
        assert_eq!(
            with(&over),
            refused("a count of more than the sources"),
            "{place}"
        );
    }
    assert!(with(&|w| w.5 = w.4).is_ok(), "all of them late is fine");
    assert_eq!(
        with(&|w| {
            w.2 = false;
            w.3 = 7;
        }),
        refused("an age with no copy")
    );
    assert_eq!(
        with(&|w| w.0 = 0),
        refused("nothing backed up, and sources"),
        "no state of nothing with sources"
    );
}
