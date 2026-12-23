#![allow(clippy::unwrap_used)]

use sysdeck_finder_index::Kind;

use super::*;

fn finder() -> (Finder, mpsc::Receiver<Request>) {
    let mut finder = Finder::new();
    let requests = finder.waiting.take().unwrap();
    (finder, requests)
}

fn type_in(finder: &mut Finder, text: &str) {
    text.chars().for_each(|c| finder.type_char(c));
}

fn told(finder: &mut Finder, message: FromJob) {
    finder.apply(Box::new(message));
}

fn rows(paths: &[&str]) -> Vec<Row> {
    paths
        .iter()
        .map(|path| Row {
            path: (*path).to_owned(),
            kind: Kind::File,
        })
        .collect()
}

fn asked(requests: &mut mpsc::Receiver<Request>) -> Vec<Request> {
    std::iter::from_fn(|| requests.try_recv().ok()).collect()
}

#[test]
fn each_character_asks_for_a_search_of_what_is_typed_with_a_number_that_goes_up() {
    let (mut finder, mut requests) = finder();
    type_in(&mut finder, "ab");
    finder.backspace();
    assert_eq!(
        asked(&mut requests),
        [
            Request::Search {
                seq: 1,
                text: "a".into()
            },
            Request::Search {
                seq: 2,
                text: "ab".into()
            },
            Request::Search {
                seq: 3,
                text: "a".into()
            },
        ]
    );
}

#[test]
fn only_the_answer_to_the_last_question_is_taken() {
    let (mut finder, _requests) = finder();
    type_in(&mut finder, "ab");
    told(
        &mut finder,
        FromJob::Results {
            seq: 1,
            rows: rows(&["old"]),
        },
    );
    assert!(finder.rows.is_empty());
    told(
        &mut finder,
        FromJob::Results {
            seq: 2,
            rows: rows(&["x", "y"]),
        },
    );
    assert_eq!(finder.rows.len(), 2);
    told(
        &mut finder,
        FromJob::Results {
            seq: 3,
            rows: rows(&["future"]),
        },
    );
    assert_eq!(finder.rows.len(), 2);
}

#[test]
fn nothing_typed_asks_nothing_and_an_answer_that_is_on_its_way_is_no_longer_wanted() {
    let (mut finder, mut requests) = finder();
    type_in(&mut finder, "a");
    told(
        &mut finder,
        FromJob::Results {
            seq: 1,
            rows: rows(&["a"]),
        },
    );
    finder.backspace();
    assert!(finder.rows.is_empty());
    assert_eq!(asked(&mut requests).len(), 1);
    told(
        &mut finder,
        FromJob::Results {
            seq: 1,
            rows: rows(&["late"]),
        },
    );
    assert!(
        finder.rows.is_empty(),
        "an answer to what was erased came back"
    );
    type_in(&mut finder, "  ");
    assert!(asked(&mut requests).is_empty());
    assert_eq!(finder.query_error, None);
}

#[test]
fn a_question_that_cannot_be_asked_says_why_and_asks_nothing() {
    let (mut finder, mut requests) = finder();
    type_in(&mut finder, "a b c d e f g h i");
    let sent = asked(&mut requests);
    assert_eq!(
        sent.len(),
        16,
        "all but the character that made the ninth word were asked"
    );
    assert_eq!(finder.query_error, Some(QueryError::TooManyWords));
    assert!(finder.rows.is_empty());
    finder.backspace();
    finder.backspace();
    assert_eq!(finder.query_error, None);
    assert!(matches!(
        asked(&mut requests).last(),
        Some(Request::Search { .. })
    ));
}

#[test]
fn the_line_stops_at_the_limit_of_bytes_and_says_so() {
    let (mut finder, _requests) = finder();
    for _ in 0..MAX_QUERY_BYTES + 10 {
        finder.type_char('a');
    }
    assert_eq!(finder.query.len(), MAX_QUERY_BYTES);
    assert_eq!(finder.query_error, Some(QueryError::TooLong));
    finder.backspace();
    assert_eq!(finder.query_error, None);
    // A character that takes two bytes does not fit in the one that is left.
    finder.type_char('é');
    assert_eq!(finder.query.len(), MAX_QUERY_BYTES - 1);
    finder.type_char('é');
    assert_eq!(finder.query.len(), MAX_QUERY_BYTES - 1);
}

#[test]
fn control_characters_are_not_typed() {
    let (mut finder, mut requests) = finder();
    for c in ['\n', '\t', '\u{1b}', '\u{0}'] {
        finder.type_char(c);
    }
    assert_eq!(finder.query, "");
    assert!(asked(&mut requests).is_empty());
}

#[test]
fn the_selection_moves_inside_the_results_and_does_not_leave_them() {
    let (mut finder, _requests) = finder();
    finder.move_by(5);
    assert_eq!(finder.selected, 0);
    type_in(&mut finder, "a");
    told(
        &mut finder,
        FromJob::Results {
            seq: 1,
            rows: rows(&["1", "2", "3", "4"]),
        },
    );
    finder.move_by(1);
    finder.move_by(1);
    assert_eq!(finder.selected, 2);
    finder.move_by(10);
    assert_eq!(finder.selected, 3);
    finder.move_by(-1);
    assert_eq!(finder.selected, 2);
    finder.move_by(-10);
    assert_eq!(finder.selected, 0);
    assert_eq!(
        finder.selected_row().map(|row| row.path.as_str()),
        Some("1")
    );
}

#[test]
fn new_results_keep_the_selection_where_there_is_still_a_row() {
    let (mut finder, _requests) = finder();
    type_in(&mut finder, "a");
    told(
        &mut finder,
        FromJob::Results {
            seq: 1,
            rows: rows(&["1", "2", "3", "4"]),
        },
    );
    finder.move_by(3);
    type_in(&mut finder, "b");
    told(
        &mut finder,
        FromJob::Results {
            seq: 2,
            rows: rows(&["1", "2"]),
        },
    );
    assert_eq!(finder.selected, 1);
    type_in(&mut finder, "c");
    told(
        &mut finder,
        FromJob::Results {
            seq: 3,
            rows: vec![],
        },
    );
    assert_eq!(finder.selected, 0);
    assert!(finder.selected_row().is_none());
}
