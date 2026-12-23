#![allow(clippy::unwrap_used)]

use sysdeck_finder_index::Kind;

use super::answers_tests::{asked, finder, told, type_in};
use super::*;

fn one_file() -> (Finder, mpsc::Receiver<Request>) {
    let (mut finder, requests) = finder();
    type_in(&mut finder, "a");
    told(
        &mut finder,
        FromJob::Results {
            seq: 1,
            rows: vec![Row {
                path: "d/f".into(),
                kind: Kind::File,
            }],
        },
    );
    (finder, requests)
}

#[test]
fn showing_asks_the_job_to_look_again_and_offers_nothing_until_it_did() {
    let (mut finder, mut requests) = finder();
    finder.ask_reveal();
    assert!(asked(&mut requests).is_empty(), "nothing is selected");
    let (mut finder, mut requests) = one_file();
    asked(&mut requests);
    finder.ask_reveal();
    assert_eq!(
        asked(&mut requests),
        [Request::Check {
            path: "d/f".into(),
            kind: Kind::File,
            then: Then::Reveal
        }]
    );
    assert_eq!(finder.take_reveal(), None);
}

#[test]
fn a_path_to_show_that_is_there_is_offered_once_and_is_not_copied() {
    let (mut finder, _requests) = one_file();
    told(
        &mut finder,
        FromJob::Checked {
            absolute: "/h/d/f".into(),
            verdict: Verdict::Present,
            then: Then::Reveal,
        },
    );
    assert_eq!(finder.notice, None);
    assert_eq!(finder.take_copy(), None);
    assert_eq!(finder.take_reveal(), Some(PathBuf::from("/h/d/f")));
    assert_eq!(finder.take_reveal(), None);
}

#[test]
fn a_path_to_show_that_is_gone_or_changed_is_not_offered_and_says_so() {
    for (verdict, notice) in [
        (Verdict::Gone, Notice::Gone),
        (Verdict::Changed, Notice::Changed),
    ] {
        let (mut finder, _requests) = one_file();
        told(
            &mut finder,
            FromJob::Checked {
                absolute: "/h/d/f".into(),
                verdict,
                then: Then::Reveal,
            },
        );
        assert_eq!(finder.notice, Some(notice));
        assert_eq!(finder.take_reveal(), None);
        assert_eq!(finder.take_copy(), None);
    }
}
