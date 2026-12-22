//! The summary of the system backups is numbers and nothing else, and what is not one is refused.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_core::backups::summary::{
    Health, MOST_SOURCES, Maintenance, Summary, SummaryError, Wire,
};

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
        maintenance: Maintenance::Interrupted,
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
                    maintenance: if health >= Health::Warn {
                        Maintenance::Interrupted
                    } else {
                        Maintenance::None
                    },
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
    assert_eq!(some().to_wire(), (2, true, true, 18_000, 5, 2, 1, 1, 1, 2));
    let none = Summary {
        oldest_good_seconds: None,
        ..some()
    };
    assert_eq!(none.to_wire(), (2, true, false, 0, 5, 2, 1, 1, 1, 2));
}

#[test]
fn what_the_service_would_never_say_is_refused_and_nothing_else_is() {
    let good = some().to_wire();
    let with = |change: &dyn Fn(&mut Wire)| {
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
        let over = |w: &mut Wire| match place {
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

#[test]
fn what_the_last_round_of_maintenance_left_is_one_byte_of_a_closed_list() {
    for (maintenance, byte) in [
        (Maintenance::None, 0),
        (Maintenance::Ok, 1),
        (Maintenance::Interrupted, 2),
        (Maintenance::Failed, 3),
        (Maintenance::Stale, 4),
    ] {
        let said = Summary {
            health: Health::Error,
            maintenance,
            ..some()
        };
        assert_eq!(said.to_wire().9, byte, "{maintenance:?}");
        assert_eq!(Summary::from_wire(said.to_wire()), Ok(said));
    }
    assert_eq!(Maintenance::default(), Maintenance::None);
    for byte in [5, 6, 127, 255] {
        let mut wire = some().to_wire();
        wire.9 = byte;
        assert_eq!(
            Summary::from_wire(wire),
            Err(SummaryError("a maintenance state that is not on the list")),
            "{byte}"
        );
    }
}

#[test]
fn a_maintenance_that_is_worse_than_the_health_is_what_the_service_would_never_say() {
    let said = |health: Health, maintenance: Maintenance| {
        Summary::from_wire(
            Summary {
                health,
                maintenance,
                ..some()
            }
            .to_wire(),
        )
    };
    let worse = Err(SummaryError("a maintenance that is worse than the health"));
    // A round that failed is an error, and one that was cut is at least a warning.
    for health in [Health::None, Health::Ok, Health::Warn] {
        assert!(
            said(health, Maintenance::Failed).is_err(),
            "failed with {health:?}"
        );
    }
    assert_eq!(said(Health::Ok, Maintenance::Failed), worse);
    assert!(said(Health::Error, Maintenance::Failed).is_ok());
    assert_eq!(said(Health::Ok, Maintenance::Interrupted), worse);
    assert!(said(Health::Warn, Maintenance::Interrupted).is_ok());
    assert!(said(Health::Error, Maintenance::Interrupted).is_ok());
    // What went well or what never ran is no reason for any state.
    for health in [Health::Ok, Health::Warn, Health::Error] {
        assert!(said(health, Maintenance::Ok).is_ok());
        assert!(said(health, Maintenance::None).is_ok());
    }
    let nothing = |maintenance| {
        Summary::from_wire(
            Summary {
                health: Health::None,
                maintenance,
                sources: 0,
                late: 0,
                failing: 0,
                offline: 0,
                never: 0,
                oldest_good_seconds: None,
                running: false,
            }
            .to_wire(),
        )
    };
    assert!(nothing(Maintenance::None).is_ok());
    assert_eq!(
        nothing(Maintenance::Ok),
        Err(SummaryError("nothing backed up, and a maintenance"))
    );
}

#[test]
fn a_maintenance_that_stopped_asks_for_a_warning_and_no_more() {
    let said = |health: Health| {
        Summary::from_wire(
            Summary {
                health,
                maintenance: Maintenance::Stale,
                ..some()
            }
            .to_wire(),
        )
    };
    let worse = Err(SummaryError("a maintenance that is worse than the health"));
    assert_eq!(said(Health::Ok), worse);
    assert!(said(Health::None).is_err());
    assert!(said(Health::Warn).is_ok());
    assert!(
        said(Health::Error).is_ok(),
        "an error of the sources is not hidden by it"
    );
    assert_eq!(some().to_wire().9, 2);
    let mut wire = some().to_wire();
    wire.9 = 4;
    assert_eq!(
        Summary::from_wire(wire).map(|s| s.maintenance),
        Ok(Maintenance::Stale)
    );
}
