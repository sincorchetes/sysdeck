mod refusals;
mod support;

use sysdeck_entry::protocol::{Event, ProtocolError, Reason, Request, VERSION};
use sysdeck_pam::Style;

use support::{Attempt, answer, begin, hello, no, run, run_keeping, start, yes};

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

/// What the dialogue kept as the password of the user who got in.
fn kept(done: &support::Run) -> Option<Vec<u8>> {
    let ready = done.result.as_ref().ok()?.as_ref()?;
    ready
        .password
        .as_ref()
        .map(|secret| secret.as_bytes().to_vec())
}

#[test]
fn the_answer_to_the_one_hidden_question_is_the_password_when_it_was_asked_to_be_kept() {
    let requests = [hello(), begin("ana"), answer("pass"), start("sway")];
    let kept_one = run_keeping(&requests, vec![yes(&[PASSWORD])], true);
    assert_eq!(kept(&kept_one), Some(b"pass".to_vec()));
    // Not asked: not kept at all.
    let not_asked = run_keeping(&requests, vec![yes(&[PASSWORD])], false);
    assert_eq!(kept(&not_asked), None);
    assert_eq!(not_asked.ready(), Some(("ana", "sway")));
}

#[test]
fn a_visible_question_and_messages_do_not_make_it_ambiguous() {
    let requests = [
        hello(),
        begin("ana"),
        Request::Answer(None),
        answer("123456"),
        answer("pass"),
        start("sway"),
    ];
    let asks = [
        (Style::Info, "Welcome"),
        (Style::Visible, "Code: "),
        PASSWORD,
    ];
    let done = run_keeping(&requests, vec![yes(&asks)], true);
    assert_eq!(kept(&done), Some(b"pass".to_vec()));
}

#[test]
fn two_hidden_questions_have_no_answer_that_can_be_taken_for_the_password() {
    let requests = [
        hello(),
        begin("ana"),
        answer("first"),
        answer("second"),
        start("sway"),
    ];
    let done = run_keeping(
        &requests,
        vec![yes(&[PASSWORD, (Style::Hidden, "Token: ")])],
        true,
    );
    assert_eq!(done.ready(), Some(("ana", "sway")));
    assert_eq!(kept(&done), None);
}

#[test]
fn a_login_with_no_hidden_question_has_no_password() {
    let requests = [hello(), begin("ana"), answer("123"), start("sway")];
    let done = run_keeping(&requests, vec![yes(&[(Style::Visible, "Code: ")])], true);
    assert_eq!(kept(&done), None);
}

#[test]
fn what_a_failed_attempt_was_answered_is_not_the_password_of_the_next() {
    let refused = Attempt {
        asks: vec![PASSWORD],
        result: no(7).result,
    };
    let requests = [
        hello(),
        begin("ana"),
        answer("wrong"),
        begin("ana"),
        Request::Answer(None),
        answer("right"),
        start("sway"),
    ];
    // The second attempt shows a message first, which is answered with nothing.
    let second = yes(&[(Style::Info, "Again"), PASSWORD]);
    let done = run_keeping(&requests, vec![refused, second], true);
    assert_eq!(kept(&done), Some(b"right".to_vec()));
}
