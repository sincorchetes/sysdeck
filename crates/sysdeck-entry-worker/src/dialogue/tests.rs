mod refusals;
mod support;

use sysdeck_entry::protocol::{Event, ProtocolError, Reason, Request, VERSION};
use sysdeck_pam::Style;

use support::{answer, begin, hello, no, run, start, yes};

const PASSWORD: (Style, &str) = (Style::Hidden, "Password: ");

const WELCOME: Event = Event::Hello { version: VERSION };

fn prompt(secret: bool, text: &str) -> Event {
    Event::Prompt {
        secret,
        text: text.to_owned(),
    }
}

#[test]
fn a_login_goes_from_the_question_of_pam_to_a_session_of_the_catalog() {
    let done = run(
        &[hello(), begin("ana"), answer("pass"), start("sway")],
        vec![yes(&[PASSWORD])],
    );

    assert_eq!(done.ready(), Some(("ana", "sway")));
    assert_eq!(
        done.sent,
        [WELCOME, prompt(true, "Password: "), Event::Ready]
    );
    assert_eq!(done.pam.heard, ["answer pass"]);
}

#[test]
fn questions_that_may_be_shown_and_messages_are_told_apart() {
    let done = run(
        &[
            hello(),
            begin("ana"),
            Request::Answer(None),
            Request::Answer(None),
            answer("123"),
            start("sway"),
        ],
        vec![yes(&[
            (Style::Info, "Welcome"),
            (Style::Error, "Careful"),
            (Style::Visible, "Code: "),
        ])],
    );

    let notice = |error, text: &str| Event::Notice {
        error,
        text: text.to_owned(),
    };
    assert_eq!(
        done.sent,
        [
            WELCOME,
            notice(false, "Welcome"),
            notice(true, "Careful"),
            prompt(false, "Code: "),
            Event::Ready
        ]
    );
    assert_eq!(done.pam.heard, ["nothing", "nothing", "answer 123"]);
}

#[test]
fn the_list_of_sessions_has_no_command_and_can_be_asked_before_and_after_logging_in() {
    let done = run(
        &[
            hello(),
            Request::ListSessions,
            begin("ana"),
            Request::ListSessions,
            start("sway"),
        ],
        vec![yes(&[])],
    );

    assert!(done.ready().is_some());
    let Event::Sessions(sessions) = &done.sent[1] else {
        panic!("no list: {:?}", done.sent);
    };
    assert_eq!(sessions[0].id, "sway");
    assert_eq!(done.sent[3], done.sent[1]);
}

#[test]
fn a_session_that_is_not_offered_is_refused_and_another_may_be_chosen() {
    let done = run(
        &[hello(), begin("ana"), start("evil"), start("sway")],
        vec![yes(&[])],
    );

    assert_eq!(done.ready(), Some(("ana", "sway")));
    assert_eq!(done.sent[2], Event::Failed(Reason::UnknownSession));
}

#[test]
fn a_cancel_after_logging_in_forgets_the_user() {
    let done = run(
        &[
            hello(),
            begin("ana"),
            Request::Cancel,
            begin("bob"),
            start("sway"),
        ],
        vec![yes(&[]), yes(&[])],
    );

    assert_eq!(done.ready(), Some(("bob", "sway")));
}

#[test]
fn a_cancel_with_nothing_in_progress_is_ignored() {
    let done = run(
        &[hello(), Request::Cancel, begin("ana"), start("sway")],
        vec![yes(&[])],
    );

    assert_eq!(done.ready(), Some(("ana", "sway")));
}

#[test]
fn a_session_cannot_be_started_by_someone_who_is_not_in() {
    for requests in [
        &[hello(), start("sway")][..],
        &[hello(), begin("ana"), start("sway")],
    ] {
        let done = run(requests, vec![no(7)]);

        assert!(matches!(done.result, Err(ProtocolError::Malformed(_))));
    }
}

#[test]
fn nothing_is_done_before_a_hello_of_the_version_spoken_here() {
    let done = run(&[begin("ana")], vec![]);
    assert!(matches!(done.result, Err(ProtocolError::Malformed(_))));
    assert!(done.sent.is_empty());

    let done = run(&[Request::Hello { version: 9 }], vec![]);
    assert!(matches!(
        done.result,
        Err(ProtocolError::UnsupportedVersion(9))
    ));
    assert!(done.pam.users.is_empty());
}
