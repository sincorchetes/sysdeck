use sysdeck_ipp::{JobState, PrinterState};

use super::*;
use crate::{
    rows::{job_row, printer_detail, printer_row},
    testing::{job, printer},
};

fn reading(printers: &[(&str, bool)], jobs: &[(i32, &str, JobState)]) -> Option<Reading> {
    Some(Reading {
        details: printers
            .iter()
            .map(|(name, default)| {
                printer_detail(&printer(name, PrinterState::Idle, &[]), *default)
            })
            .collect(),
        printers: printers
            .iter()
            .map(|(name, default)| printer_row(&printer(name, PrinterState::Idle, &[]), *default))
            .collect(),
        jobs: jobs
            .iter()
            .map(|(id, uuid, state)| job_row(&job(*id, uuid, "P", *state, &[])))
            .collect(),
    })
}

const BOTH: Change = Change {
    jobs: true,
    printers: true,
};
const NOTHING: Change = Change {
    jobs: false,
    printers: false,
};

#[test]
fn what_is_read_is_told_once_and_only_what_changed() {
    let mut state = State::default();
    let first = reading(&[("P", true)], &[(1, "a", JobState::Pending)]);
    assert_eq!(state.apply(first), BOTH);
    let same = reading(&[("P", true)], &[(1, "a", JobState::Pending)]);
    assert_eq!(state.apply(same), NOTHING);
    let moved = reading(&[("P", true)], &[(1, "a", JobState::Processing)]);
    assert_eq!(
        state.apply(moved),
        Change {
            jobs: true,
            printers: false
        }
    );
    let other = reading(&[("P", false)], &[(1, "a", JobState::Processing)]);
    assert_eq!(
        state.apply(other),
        Change {
            jobs: false,
            printers: true
        }
    );
}

#[test]
fn cups_going_away_is_told_once_and_clears_what_it_held() {
    let mut state = State::default();
    assert_eq!(state.apply(None), NOTHING);
    state.apply(reading(&[("P", true)], &[(1, "a", JobState::Pending)]));
    assert_eq!(state.apply(None), BOTH);
    assert_eq!(state.apply(None), NOTHING);
    assert!(state.list_printers().is_empty() && state.list_jobs().is_empty());
    assert!(!state.status(0).0);
    let back = reading(&[("P", true)], &[]);
    assert_eq!(
        state.apply(back),
        Change {
            jobs: false,
            printers: true
        }
    );
    assert!(state.status(0).0);
}

#[test]
fn the_default_printer_comes_first() {
    let mut state = State::default();
    state.apply(reading(&[("A", false), ("B", true), ("C", false)], &[]));
    let names: Vec<_> = state.list_printers().into_iter().map(|row| row.0).collect();
    assert_eq!(names, ["B", "A", "C"]);
}

#[test]
fn no_more_printers_than_the_most_are_kept() {
    let mut state = State::default();
    let many: Vec<_> = (0..80).map(|n| (format!("P{n}"), false)).collect();
    let borrowed: Vec<_> = many
        .iter()
        .map(|(name, default)| (name.as_str(), *default))
        .collect();
    state.apply(reading(&borrowed, &[]));
    assert_eq!(state.list_printers().len(), MOST_PRINTERS);
}

#[test]
fn a_job_that_ended_stays_when_cupsd_forgets_it() {
    let mut state = State::default();
    state.apply(reading(
        &[],
        &[(1, "a", JobState::Completed), (2, "b", JobState::Pending)],
    ));
    let told = state.apply(reading(&[], &[(2, "b", JobState::Pending)]));
    assert_eq!(told, NOTHING);
    let ids: Vec<_> = state.list_jobs().into_iter().map(|row| row.0).collect();
    assert_eq!(ids, [2, 1]);
}

#[test]
fn a_job_that_did_not_end_is_not_kept_when_cupsd_forgets_it() {
    let mut state = State::default();
    state.apply(reading(&[], &[(1, "a", JobState::Pending)]));
    assert_eq!(
        state.apply(reading(&[], &[])),
        Change {
            jobs: true,
            printers: false
        }
    );
    assert!(state.list_jobs().is_empty());
}

#[test]
fn the_same_id_with_another_uuid_is_another_job() {
    let mut state = State::default();
    state.apply(reading(&[], &[(1, "old", JobState::Completed)]));
    state.apply(reading(&[], &[(1, "new", JobState::Completed)]));
    let uuids: Vec<_> = state.list_jobs().into_iter().map(|row| row.1).collect();
    assert_eq!(uuids.len(), 2);
    assert!(uuids.contains(&"old".to_owned()) && uuids.contains(&"new".to_owned()));
}

#[test]
fn only_the_last_ones_that_ended_are_remembered() {
    let mut state = State::default();
    for id in 1..=70 {
        state.apply(reading(
            &[],
            &[(id, &format!("u{id}"), JobState::Completed)],
        ));
    }
    let ids: Vec<_> = state.list_jobs().into_iter().map(|row| row.0).collect();
    assert_eq!(ids.len(), MOST_REMEMBERED);
    assert_eq!(ids.first(), Some(&70));
    assert_eq!(ids.last(), Some(&21));
}

#[test]
fn the_jobs_are_newest_first_and_no_more_than_the_most() {
    let mut state = State::default();
    let many: Vec<_> = (1..=250)
        .map(|id| (id, format!("u{id}"), JobState::Pending))
        .collect();
    let borrowed: Vec<_> = many
        .iter()
        .map(|(id, uuid, state)| (*id, uuid.as_str(), *state))
        .collect();
    state.apply(reading(&[], &borrowed));
    let ids: Vec<_> = state.list_jobs().into_iter().map(|row| row.0).collect();
    assert_eq!(ids.len(), MOST_JOBS);
    assert_eq!(ids.first(), Some(&250));
    assert!(ids.windows(2).all(|pair| pair[0] > pair[1]));
}

#[test]
fn it_is_busy_while_a_job_is_waiting_or_printing_and_not_after() {
    let mut state = State::default();
    assert!(!state.is_busy());
    state.apply(reading(&[], &[(1, "a", JobState::Held)]));
    assert!(state.is_busy());
    state.apply(reading(&[], &[(1, "a", JobState::Processing)]));
    assert!(state.is_busy());
    state.apply(reading(&[], &[(1, "a", JobState::Completed)]));
    assert!(!state.is_busy());
}

#[test]
fn the_status_counts_what_the_icon_shows() {
    let mut state = State::default();
    let now = 1_000_000;
    let mut failed = job_row(&job(4, "d", "P", JobState::Aborted, &[]));
    failed.8 = now - 60;
    let mut old = job_row(&job(5, "e", "P", JobState::Aborted, &[]));
    old.8 = now - RECENT_SECONDS - 1;
    let mut stopped = printer_row(&printer("Q", PrinterState::Stopped, &["offline"]), false);
    stopped.4 = "offline".into();
    state.apply(Some(Reading {
        details: vec![],
        printers: vec![
            printer_row(&printer("P", PrinterState::Idle, &[]), true),
            stopped,
        ],
        jobs: vec![
            job_row(&job(1, "a", "P", JobState::Pending, &[])),
            job_row(&job(2, "b", "P", JobState::Held, &[])),
            job_row(&job(3, "c", "P", JobState::Processing, &[])),
            failed,
            old,
            job_row(&job(6, "f", "P", JobState::Completed, &[])),
        ],
    }));
    assert_eq!(state.status(now), (true, 2, 2, 1, 1, true));
}

#[test]
fn the_age_of_a_failure_is_counted_from_its_end_or_else_from_its_creation() {
    let mut state = State::default();
    let mut ended = job_row(&job(1, "a", "P", JobState::Aborted, &[]));
    ended.7 = 1;
    ended.8 = 5_000;
    let mut never_ended = job_row(&job(2, "b", "P", JobState::Aborted, &[]));
    never_ended.7 = 1;
    never_ended.8 = 0;
    state.apply(Some(Reading {
        details: vec![],
        printers: vec![],
        jobs: vec![ended, never_ended],
    }));
    assert_eq!(state.status(5_000 + RECENT_SECONDS).4, 1);
    assert_eq!(state.status(5_000 + RECENT_SECONDS + 1).4, 0);
}

#[test]
fn a_user_cancel_is_not_a_failure_but_a_system_cancel_is() {
    let mut state = State::default();
    let by_user = job_row(&job(
        1,
        "a",
        "P",
        JobState::Canceled,
        &["job-canceled-by-user"],
    ));
    let by_system = job_row(&job(
        2,
        "b",
        "P",
        JobState::Canceled,
        &["job-canceled-at-device"],
    ));
    state.apply(Some(Reading {
        details: vec![],
        printers: vec![],
        jobs: vec![by_user, by_system],
    }));
    assert_eq!(state.status(1_003).4, 1);
}

#[test]
fn the_details_come_with_the_rows_default_first_and_a_change_of_only_a_detail_is_told() {
    let mut state = State::default();
    state.apply(reading(&[("A", false), ("B", true)], &[]));
    let names: Vec<String> = state
        .list_printer_details()
        .into_iter()
        .map(|p| p.0)
        .collect();
    assert_eq!(names, ["B", "A"]);
    let rows: Vec<String> = state.list_printers().into_iter().map(|p| p.0).collect();
    assert_eq!(rows, names, "the same printers in the same order");

    // Only the place of a printer changed: the rows are the same, the detail is not.
    let mut moved = reading(&[("A", false), ("B", true)], &[]).unwrap();
    moved.details[0].7 = "Floor 3".into();
    let told = state.apply(Some(moved));
    assert!(told.printers);
    assert_eq!(state.list_printer_details()[1].7, "Floor 3");
}

#[test]
fn no_more_details_are_kept_than_printers_and_none_while_cups_does_not_answer() {
    let mut state = State::default();
    let many: Vec<(String, bool)> = (0..80).map(|n| (format!("P{n}"), false)).collect();
    let many: Vec<(&str, bool)> = many.iter().map(|(name, d)| (name.as_str(), *d)).collect();
    state.apply(reading(&many, &[]));
    assert_eq!(state.list_printer_details().len(), MOST_PRINTERS);
    state.apply(None);
    assert!(state.list_printer_details().is_empty());
}
