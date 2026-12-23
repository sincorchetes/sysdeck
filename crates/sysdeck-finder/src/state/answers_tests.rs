#![allow(clippy::unwrap_used)]

use sysdeck_finder_index::Kind;

use super::*;
use crate::model::Summary;

pub(super) fn finder() -> (Finder, mpsc::Receiver<Request>) {
    let mut finder = Finder::new();
    let requests = finder.waiting.take().unwrap();
    (finder, requests)
}

pub(super) fn type_in(finder: &mut Finder, text: &str) {
    text.chars().for_each(|c| finder.type_char(c));
}

pub(super) fn told(finder: &mut Finder, message: FromJob) {
    finder.apply(Box::new(message));
}

fn ready() -> IndexState {
    IndexState::Ready(Summary {
        entries: 3,
        scanned_at: 1,
        partial: false,
        skipped: 0,
    })
}

pub(super) fn asked(requests: &mut mpsc::Receiver<Request>) -> Vec<Request> {
    std::iter::from_fn(|| requests.try_recv().ok()).collect()
}

#[test]
fn copying_asks_the_job_to_look_again_at_the_path_under_the_cursor() {
    let (mut finder, mut requests) = finder();
    finder.ask_copy();
    assert!(asked(&mut requests).is_empty(), "nothing is selected");
    type_in(&mut finder, "a");
    told(
        &mut finder,
        FromJob::Results {
            seq: 1,
            rows: vec![
                Row {
                    path: "d".into(),
                    kind: Kind::Directory,
                },
                Row {
                    path: "d/f".into(),
                    kind: Kind::File,
                },
            ],
        },
    );
    asked(&mut requests);
    finder.move_by(1);
    finder.ask_copy();
    assert_eq!(
        asked(&mut requests),
        [Request::Check {
            path: "d/f".into(),
            kind: Kind::File,
            then: Then::Copy
        }]
    );
    assert_eq!(
        finder.take_copy(),
        None,
        "nothing is offered until it was looked at"
    );
}

#[test]
fn a_path_that_is_there_is_offered_once_and_one_that_is_not_never() {
    let (mut finder, _requests) = finder();
    told(
        &mut finder,
        FromJob::Checked {
            absolute: "/h/a".into(),
            verdict: Verdict::Present,
            then: Then::Copy,
        },
    );
    assert_eq!(finder.notice, Some(Notice::Copied("/h/a".into())));
    assert_eq!(finder.take_copy().as_deref(), Some("/h/a"));
    assert_eq!(finder.take_copy(), None);
    told(
        &mut finder,
        FromJob::Checked {
            absolute: "/h/b".into(),
            verdict: Verdict::Gone,
            then: Then::Copy,
        },
    );
    assert_eq!(finder.notice, Some(Notice::Gone));
    told(
        &mut finder,
        FromJob::Checked {
            absolute: "/h/c".into(),
            verdict: Verdict::Changed,
            then: Then::Copy,
        },
    );
    assert_eq!(finder.notice, Some(Notice::Changed));
    assert_eq!(finder.take_copy(), None);
}

#[test]
fn a_scan_is_asked_once_until_its_index_comes() {
    let (mut finder, mut requests) = finder();
    finder.ask_scan();
    assert_eq!(asked(&mut requests), [Request::Scan]);
    told(&mut finder, FromJob::ScanStarted(Ok(())));
    assert!(finder.scanning);
    assert_eq!(finder.notice, Some(Notice::ScanStarted));
    finder.ask_scan();
    assert!(asked(&mut requests).is_empty(), "one is going on");
    told(&mut finder, FromJob::Index(ready()));
    assert!(!finder.scanning);
    assert_eq!(finder.notice, Some(Notice::IndexUpdated));
    finder.ask_scan();
    assert_eq!(asked(&mut requests), [Request::Scan]);
}

#[test]
fn a_scan_that_could_not_be_started_says_so_and_can_be_asked_again() {
    let (mut finder, mut requests) = finder();
    told(&mut finder, FromJob::ScanStarted(Ok(())));
    told(&mut finder, FromJob::ScanStarted(Err("no manager".into())));
    assert!(!finder.scanning);
    assert_eq!(finder.notice, Some(Notice::ScanFailed("no manager".into())));
    finder.ask_scan();
    assert_eq!(asked(&mut requests), [Request::Scan]);
}

#[test]
fn an_index_that_is_not_after_a_scan_is_not_said_to_be_new() {
    let (mut finder, _requests) = finder();
    told(&mut finder, FromJob::Index(ready()));
    assert_eq!(finder.notice, None);
    assert_eq!(finder.index, ready());
    told(&mut finder, FromJob::Index(IndexState::Missing));
    assert_eq!(finder.index, IndexState::Missing);
}

#[test]
fn a_scan_does_not_end_with_an_index_that_is_not_one() {
    let (mut finder, _requests) = finder();
    told(&mut finder, FromJob::ScanStarted(Ok(())));
    told(
        &mut finder,
        FromJob::Index(IndexState::Unreadable("bad".into())),
    );
    assert!(finder.scanning);
}

#[test]
fn a_new_index_asks_again_what_is_typed_and_only_if_something_is() {
    let (mut finder, mut requests) = finder();
    told(&mut finder, FromJob::Index(ready()));
    assert!(asked(&mut requests).is_empty());
    type_in(&mut finder, "ab");
    asked(&mut requests);
    told(&mut finder, FromJob::Index(ready()));
    assert_eq!(
        asked(&mut requests),
        [Request::Search {
            seq: 3,
            text: "ab".into()
        }]
    );
}

#[test]
fn escape_clears_the_line_and_only_when_it_is_empty_asks_to_go_back() {
    let (mut finder, _requests) = finder();
    type_in(&mut finder, "ab");
    finder.escape();
    assert_eq!(finder.query, "");
    assert!(!finder.take_release());
    finder.escape();
    assert!(finder.take_release());
    assert!(!finder.take_release());
}

#[test]
fn the_next_key_takes_the_notice_away() {
    let (mut finder, _requests) = finder();
    told(&mut finder, FromJob::ScanStarted(Ok(())));
    assert!(finder.notice.is_some());
    finder.type_char('a');
    assert_eq!(finder.notice, None);
    told(
        &mut finder,
        FromJob::Checked {
            absolute: "/a".into(),
            verdict: Verdict::Gone,
            then: Then::Copy,
        },
    );
    finder.move_by(1);
    assert_eq!(finder.notice, None);
    told(
        &mut finder,
        FromJob::Checked {
            absolute: "/a".into(),
            verdict: Verdict::Gone,
            then: Then::Copy,
        },
    );
    finder.clear_line();
    assert_eq!(finder.notice, None);
}

#[test]
fn what_is_not_from_the_job_is_not_listened_to() {
    let (mut finder, _requests) = finder();
    finder.apply(Box::new(5_u8));
    finder.apply(Box::new("text"));
    assert_eq!(finder.index, IndexState::Loading);
    assert!(finder.rows.is_empty());
}

#[test]
fn a_job_that_is_gone_or_a_queue_that_is_full_does_not_stop_the_panel() {
    let (mut finder, requests) = finder();
    drop(requests);
    type_in(&mut finder, "abc");
    finder.ask_scan();
    let mut finder = Finder::new();
    for _ in 0..WAITING + 20 {
        finder.type_char('a');
    }
    assert_eq!(finder.query.len(), WAITING + 20);
}
