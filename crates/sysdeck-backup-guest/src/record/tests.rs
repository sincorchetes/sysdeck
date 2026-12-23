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

const NOTHING: Outcome = Outcome::Skipped(Skipped::NothingOnTheRun);
const FROZEN: Outcome = Outcome::Frozen { partial: false };

#[test]
fn every_outcome_is_written_and_read_back_and_has_its_own_word() {
    let outcomes = every_outcome();
    let record = Record {
        machines: outcomes
            .iter()
            .enumerate()
            .map(|(n, outcome)| (uuid(n as u128 + 1), *outcome, 1_766_448_000 + n as u64))
            .collect(),
    };
    let text = record.render();
    assert_eq!(Record::parse(&text).unwrap(), record);
    let mut words: Vec<&str> = text
        .lines()
        .map(|line| line.split(' ').nth(1).unwrap())
        .collect();
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), outcomes.len());
}

#[test]
fn the_form_is_fixed_and_an_empty_text_is_an_empty_record() {
    let record = Record {
        machines: vec![
            (uuid(2), Outcome::CrashConsistent(Why::AgentUnavailable), 9),
            (
                DomainUuid::parse(UUID).unwrap(),
                Outcome::Frozen { partial: true },
                7,
            ),
        ],
    };
    assert_eq!(
        record.render(),
        format!(
            "00000000-0000-0000-0000-000000000002 crash_agent_unavailable 9\n{UUID} frozen_partial 7\n"
        )
    );
    assert_eq!(Record::parse("").unwrap(), Record::default());
    assert_eq!(Record::default().render(), "");
}

#[test]
fn a_record_that_is_not_exactly_that_is_an_error_and_names_the_line() {
    let good = format!("{UUID} frozen 1\n");
    let wrong_lines = [
        format!("{UUID} frozen\n"),
        format!("{UUID} frozen 1 2\n"),
        format!("{UUID}  frozen 1\n"),
        format!("{UUID} frozen 1 \n"),
        format!(" {UUID} frozen 1\n"),
        format!("{UUID} Frozen 1\n"),
        format!("{UUID} crash_ 1\n"),
        format!("{UUID} crash_unknown 1\n"),
        format!("{UUID} skipped 1\n"),
        format!("{UUID} frozen -1\n"),
        format!("{UUID} frozen 01\n"),
        format!("{UUID} frozen {}\n", "9".repeat(21)),
        format!("{UUID} frozen x\n"),
        format!("{} frozen 1\n", UUID.to_uppercase()),
        "00000000-0000-0000-0000-000000000000 frozen 1\n".to_owned(),
        "at=1\n".to_owned(),
        "\n".to_owned(),
    ];
    for text in wrong_lines {
        assert!(
            matches!(
                Record::parse(&format!("{good}{text}")),
                Err(CodecError::Line { number: 2, .. })
            ),
            "{text:?}"
        );
    }
    assert!(Record::parse(&format!("{UUID} frozen 1\r\n")).is_err());
}

#[test]
fn the_uuids_have_to_be_in_order_and_each_once() {
    let two = |a: u128, b: u128| format!("{} frozen 1\n{} frozen 1\n", uuid(a), uuid(b));
    assert!(Record::parse(&two(1, 2)).is_ok());
    assert_eq!(
        Record::parse(&two(2, 1)),
        Err(wrong(2, "the uuids in order, each once"))
    );
    assert_eq!(
        Record::parse(&two(1, 1)),
        Err(wrong(2, "the uuids in order, each once"))
    );
}

#[test]
fn the_largest_record_fits_and_one_more_line_does_not() {
    let machines: Vec<(DomainUuid, Outcome, u64)> = (1..=MAX_DOMAINS as u128)
        .map(|n| (uuid(n), Outcome::Aborted(Why::AgentUnavailable), u64::MAX))
        .collect();
    let record = Record { machines };
    let text = record.render();
    assert!(text.len() <= MAX_RECORD_BYTES);
    assert_eq!(Record::parse(&text).unwrap(), record);
    let more = format!("{text}{} frozen 1\n", uuid(999));
    assert_eq!(Record::parse(&more), Err(CodecError::TooManyLines));
    assert_eq!(
        Record::parse(&" ".repeat(MAX_RECORD_BYTES + 1)),
        Err(CodecError::TooLarge)
    );
}

#[test]
fn the_plan_says_what_became_of_a_machine_until_the_unit_changes_it() {
    for (action, outcome) in [
        (Action::Freeze { partial: false }, FROZEN),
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
    for (cause, why) in [
        (Cause::Missing, Why::Missing),
        (Cause::Changed, Why::Changed),
        (Cause::Unplaced, Why::Unplaced),
        (Cause::Partial, Why::Partial),
    ] {
        assert_eq!(Why::from(cause), why);
    }
}

#[test]
fn what_needs_a_look_is_a_guest_left_frozen_or_a_run_that_was_stopped() {
    let one = |outcome| Record {
        machines: vec![(uuid(1), outcome, 1)],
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
    assert!(!Record::default().needs_attention());
}

fn record(lines: &[(u128, Outcome, u64)]) -> Record {
    Record {
        machines: lines.iter().map(|(n, o, at)| (uuid(*n), *o, *at)).collect(),
    }
}

#[test]
fn a_machine_that_the_pass_acted_on_takes_its_word_and_its_time() {
    let old = record(&[(1, Outcome::CrashConsistent(Why::AgentUnavailable), 10)]);
    let merged = old.merge(&[(uuid(1), FROZEN)], 20, &[uuid(1)]);
    assert_eq!(merged, record(&[(1, FROZEN, 20)]));
    // A machine that was not running is something the run said of it too.
    let off = old.merge(
        &[(uuid(1), Outcome::Skipped(Skipped::NotRunning))],
        30,
        &[uuid(1)],
    );
    assert_eq!(
        off,
        record(&[(1, Outcome::Skipped(Skipped::NotRunning), 30)])
    );
}

#[test]
fn a_run_of_another_volume_does_not_hide_what_an_earlier_one_said() {
    let bad = Outcome::CrashConsistent(Why::AgentUnavailable);
    let old = record(&[(1, bad, 10), (2, FROZEN, 10)]);
    let merged = old.merge(
        &[(uuid(1), NOTHING), (uuid(2), NOTHING)],
        99,
        &[uuid(1), uuid(2)],
    );
    assert_eq!(merged, old);
    // One of them is touched by this run and the other is not.
    let mixed = old.merge(
        &[(uuid(1), NOTHING), (uuid(2), Outcome::ThawFailed)],
        99,
        &[uuid(1), uuid(2)],
    );
    assert_eq!(mixed, record(&[(1, bad, 10), (2, Outcome::ThawFailed, 99)]));
}

#[test]
fn a_machine_that_is_not_in_the_pass_keeps_its_line_and_a_new_one_with_nothing_has_none() {
    let old = record(&[(1, FROZEN, 10)]);
    let merged = old.merge(&[(uuid(2), NOTHING)], 50, &[uuid(1), uuid(2)]);
    assert_eq!(merged, old);
    let first = Record::default().merge(&[(uuid(2), FROZEN)], 50, &[uuid(2)]);
    assert_eq!(first, record(&[(2, FROZEN, 50)]));
}

#[test]
fn a_machine_that_left_the_profile_goes_and_one_that_was_never_in_it_is_not_added() {
    let old = record(&[(1, FROZEN, 10), (2, FROZEN, 10)]);
    let merged = old.merge(&[(uuid(2), FROZEN), (uuid(3), FROZEN)], 60, &[uuid(2)]);
    assert_eq!(merged, record(&[(2, FROZEN, 60)]));
    assert_eq!(old.merge(&[], 60, &[]), Record::default());
}

#[test]
fn the_merged_record_is_in_order_without_repeats_and_never_longer_than_the_bound() {
    let profile: Vec<DomainUuid> = [5, 3, 9, 3, 1].into_iter().map(uuid).collect();
    let pass: Vec<(DomainUuid, Outcome)> = profile.iter().map(|u| (*u, FROZEN)).collect();
    let merged = Record::default().merge(&pass, 1, &profile);
    let who: Vec<DomainUuid> = merged.machines.iter().map(|(u, _, _)| *u).collect();
    assert_eq!(who, [uuid(1), uuid(3), uuid(5), uuid(9)]);
    assert_eq!(Record::parse(&merged.render()).unwrap(), merged);
    let many: Vec<DomainUuid> = (1..=MAX_DOMAINS as u128 + 10).map(uuid).collect();
    let pass: Vec<(DomainUuid, Outcome)> = many.iter().map(|u| (*u, FROZEN)).collect();
    assert_eq!(
        Record::default().merge(&pass, 1, &many).machines.len(),
        MAX_DOMAINS
    );
}
