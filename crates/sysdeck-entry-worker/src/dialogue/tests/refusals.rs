//! The ways of not getting in: what is said, how many times, and giving up in the middle.

use sysdeck_entry::protocol::{Event, ProtocolError, Reason, Request};
use sysdeck_pam::Style;

use super::support::{answer, begin, hello, no, no_account, run, start, yes};
use super::{PASSWORD, WELCOME};

#[test]
fn a_wrong_password_and_an_unknown_user_are_answered_the_same() {
    // 7 is AUTH_ERR and 10 is USER_UNKNOWN.
    let wrong = run(&[hello(), begin("ana")], vec![no(7)]);
    let unknown = run(&[hello(), begin("nobody-here")], vec![no(10)]);

    assert_eq!(wrong.sent, [WELCOME, Event::Rejected]);
    assert_eq!(unknown.sent, wrong.sent);
}

#[test]
fn a_name_that_cannot_be_a_user_is_rejected_without_asking_pam_and_counts_as_an_attempt() {
    let requests = [
        hello(),
        begin("a/b"),
        begin(".."),
        begin("ana"),
        begin("bob"),
    ];

    let done = run(&requests, vec![no(7)]);

    assert!(matches!(done.result, Ok(None)));
    assert_eq!(
        done.sent,
        [WELCOME, Event::Rejected, Event::Rejected, Event::Rejected]
    );
    assert_eq!(done.pam.users, ["ana"]);
}

#[test]
fn an_account_that_may_not_log_in_is_told_why() {
    for (code, reason) in [
        (12, Reason::MustChangePassword),
        (13, Reason::AccountExpired),
        (6, Reason::AccountDenied),
        (4, Reason::Unavailable),
    ] {
        let done = run(&[hello(), begin("ana")], vec![no_account(code)]);

        assert_eq!(done.sent[1], Event::Failed(reason), "{code}");
    }
}

#[test]
fn a_connection_is_good_for_three_attempts() {
    let requests = [hello(), begin("a"), begin("b"), begin("c"), begin("d")];

    let done = run(&requests, vec![no(7), no(7), no(7)]);

    assert!(matches!(done.result, Ok(None)));
    assert_eq!(done.pam.users, ["a", "b", "c"]);
}

#[test]
fn the_attempts_that_are_cancelled_count_too() {
    let cancelled = || yes(&[PASSWORD]);
    let mut requests = vec![hello()];
    for _ in 0..4 {
        requests.extend([begin("ana"), Request::Cancel]);
    }

    let done = run(&requests, vec![cancelled(), cancelled(), cancelled()]);

    assert!(matches!(done.result, Ok(None)));
    assert_eq!(done.pam.users.len(), 3);
}

#[test]
fn a_cancelled_attempt_lets_nobody_in_even_if_pam_says_yes_and_goes_on_asking() {
    let done = run(
        &[hello(), begin("ana"), Request::Cancel, start("sway")],
        vec![yes(&[PASSWORD, (Style::Info, "more")])],
    );

    // Pam heard the cancel twice and the greeter was asked only once; no `Ready`.
    assert_eq!(done.pam.heard, ["cancel", "cancel"]);
    assert_eq!(done.sent.len(), 2, "{:?}", done.sent);
    assert!(matches!(done.result, Err(ProtocolError::Malformed(_))));
}

#[test]
fn a_reply_that_does_not_fit_the_question_closes_the_connection() {
    for reply in [Request::Answer(None), start("sway"), begin("bob")] {
        let done = run(&[hello(), begin("ana"), reply], vec![yes(&[PASSWORD])]);

        assert!(matches!(done.result, Err(ProtocolError::Malformed(_))));
        assert!(!done.sent.contains(&Event::Ready));
    }
    // An answer to a message that asked nothing.
    let done = run(
        &[hello(), begin("ana"), answer("x")],
        vec![yes(&[(Style::Info, "hello")])],
    );
    assert!(matches!(done.result, Err(ProtocolError::Malformed(_))));
}

#[test]
fn a_greeter_that_hangs_up_in_the_middle_lets_nobody_in() {
    let done = run(&[hello(), begin("ana")], vec![yes(&[PASSWORD])]);

    assert!(matches!(done.result, Err(ProtocolError::Io(_))));
    assert!(!done.sent.contains(&Event::Ready));
}

#[test]
fn an_abort_of_pam_takes_no_further_attempt() {
    // 26 is ABORT.
    for attempt in [no(26), no_account(26)] {
        let done = run(&[hello(), begin("ana"), begin("bob")], vec![attempt]);

        assert!(matches!(done.result, Ok(None)));
        assert_eq!(done.sent[1], Event::Failed(Reason::Unavailable));
        assert_eq!(done.pam.users, ["ana"]);
    }
}
