#![allow(clippy::unwrap_used)]

use super::*;

const UUID: &str = "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11";

fn uuid(n: u128) -> DomainUuid {
    DomainUuid::from_bytes(n.to_be_bytes()).unwrap()
}

fn every_outcome() -> Vec<Outcome> {
    let whys = WHYS.map(|(why, _)| why);
    let mut all = vec![
        Outcome::Frozen { partial: false },
        Outcome::Frozen { partial: true },
        Outcome::Skipped(Skipped::NotRunning),
        Outcome::Skipped(Skipped::NothingOnTheRun),
        Outcome::ThawFailed,
    ];
    all.extend(whys.iter().map(|why| Outcome::CrashConsistent(*why)));
    all.extend(whys.iter().map(|why| Outcome::Aborted(*why)));
    all
}

#[test]
fn every_outcome_is_written_and_read_back_and_has_its_own_word() {
    let outcomes = every_outcome();
    let record = Record {
        at: 1_766_448_000,
        machines: outcomes
            .iter()
            .enumerate()
            .map(|(n, outcome)| (uuid(n as u128 + 1), *outcome))
            .collect(),
    };
    let text = record.render();
    assert_eq!(Record::parse(&text).unwrap(), record);
    let mut words: Vec<&str> = text
        .lines()
        .skip(1)
        .map(|line| line.split_once(' ').unwrap().1)
        .collect();
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), outcomes.len());
}

#[test]
fn the_form_is_fixed() {
    let record = Record {
        at: 7,
        machines: vec![
            (
                DomainUuid::parse(UUID).unwrap(),
                Outcome::Frozen { partial: true },
            ),
            (uuid(2), Outcome::CrashConsistent(Why::AgentUnavailable)),
        ],
    };
    assert_eq!(
        record.render(),
        format!(
            "at=7\n{UUID} frozen_partial\n00000000-0000-0000-0000-000000000002 crash_agent_unavailable\n"
        )
    );
    assert_eq!(Record::parse("at=0\n").unwrap().machines, []);
}

#[test]
fn a_record_that_is_not_exactly_that_is_an_error() {
    for text in [
        "".to_owned(),
        "\n".to_owned(),
        "at=\n".to_owned(),
        "at=01\n".to_owned(),
        "at=-1\n".to_owned(),
        "at=1 \n".to_owned(),
        format!("at={}\n", "9".repeat(21)),
        "when=1\n".to_owned(),
        format!("{UUID} frozen\n"),
        format!("at=1\n{UUID}\n"),
        format!("at=1\n{UUID}  frozen\n"),
        format!("at=1\n{UUID} Frozen\n"),
        format!("at=1\n{UUID} crash_\n"),
        format!("at=1\n{UUID} crash_unknown\n"),
        format!("at=1\n{UUID} skipped\n"),
        format!("at=1\n{} frozen\n", UUID.to_uppercase()),
        "at=1\n00000000-0000-0000-0000-000000000000 frozen\n".to_owned(),
        format!("at=1\n{UUID} frozen\n{UUID} thaw_failed\n"),
        format!("at=1\r\n{UUID} frozen\n"),
    ] {
        assert!(Record::parse(&text).is_err(), "{text:?}");
    }
    assert_eq!(
        Record::parse(&format!("at=1\n{UUID} frozen\n{UUID} thaw_failed\n")),
        Err(wrong(3, "a machine twice"))
    );
}

#[test]
fn the_largest_pass_fits_and_one_more_does_not() {
    let machines: Vec<(DomainUuid, Outcome)> = (1..=MAX_DOMAINS as u128)
        .map(|n| (uuid(n), Outcome::CrashConsistent(Why::AgentUnavailable)))
        .collect();
    let record = Record {
        at: u64::MAX,
        machines,
    };
    let text = record.render();
    assert!(text.len() <= MAX_RECORD_BYTES);
    assert_eq!(Record::parse(&text).unwrap(), record);
    let more = format!("{text}{} frozen\n", uuid(999));
    assert_eq!(Record::parse(&more), Err(CodecError::TooManyLines));
    assert_eq!(
        Record::parse(&format!("at=1\n{}", "#".repeat(MAX_RECORD_BYTES))),
        Err(CodecError::TooLarge)
    );
}

#[test]
fn the_plan_says_what_became_of_a_machine_until_the_unit_changes_it() {
    for (action, outcome) in [
        (
            Action::Freeze { partial: false },
            Outcome::Frozen { partial: false },
        ),
        (
            Action::Freeze { partial: true },
            Outcome::Frozen { partial: true },
        ),
        (
            Action::Skip(Skipped::NotRunning),
            Outcome::Skipped(Skipped::NotRunning),
        ),
        (
            Action::CrashConsistent(Cause::Changed),
            Outcome::CrashConsistent(Why::Changed),
        ),
        (
            Action::Abort(Cause::Partial),
            Outcome::Aborted(Why::Partial),
        ),
    ] {
        assert_eq!(Outcome::from(action), outcome);
    }
    let causes = [
        (Cause::Missing, Why::Missing),
        (Cause::Changed, Why::Changed),
        (Cause::Unplaced, Why::Unplaced),
        (Cause::Partial, Why::Partial),
    ];
    for (cause, why) in causes {
        assert_eq!(Why::from(cause), why);
    }
}

#[test]
fn what_needs_a_look_is_a_guest_left_frozen_or_a_run_that_was_stopped() {
    let one = |outcome| Record {
        at: 1,
        machines: vec![(uuid(1), outcome)],
    };
    for quiet in [
        Outcome::Frozen { partial: true },
        Outcome::Skipped(Skipped::NotRunning),
        Outcome::CrashConsistent(Why::TimedOut),
    ] {
        assert!(!one(quiet).needs_attention(), "{quiet:?}");
    }
    for loud in [Outcome::ThawFailed, Outcome::Aborted(Why::AgentUnavailable)] {
        assert!(one(loud).needs_attention(), "{loud:?}");
    }
    assert!(
        !Record {
            at: 1,
            machines: vec![]
        }
        .needs_attention()
    );
}
