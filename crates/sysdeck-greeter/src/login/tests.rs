use std::collections::VecDeque;

use super::*;
use crate::ipc::{ErrorKind, Greetd, MessageKind, Request, Response};

/// greetd answering with what it was given, and remembering what it was asked.
struct Script {
    replies: VecDeque<Response>,
    seen: Vec<Request>,
}

impl Greetd for Script {
    fn call(&mut self, request: &Request) -> io::Result<Response> {
        self.seen.push(request.clone());
        Ok(self.replies.pop_front().unwrap_or(Response::Success))
    }
}

fn login(replies: Vec<Response>) -> Login<Script> {
    Login::new(Script {
        replies: replies.into(),
        seen: vec![],
    })
}

fn ask(kind: MessageKind, text: &str) -> Response {
    Response::AuthMessage {
        auth_message_type: kind,
        auth_message: text.to_owned(),
    }
}

fn refusal(kind: ErrorKind, text: &str) -> Response {
    Response::Error {
        error_type: kind,
        description: text.to_owned(),
    }
}

fn session() -> Session {
    Session {
        id: "niri".into(),
        name: "niri".into(),
        command: vec!["niri-session".into()],
        desktops: vec!["niri".into()],
    }
}

#[test]
fn a_user_a_password_and_a_session_start_the_session() {
    let mut login = login(vec![
        ask(MessageKind::Secret, "Password: "),
        Response::Success,
        Response::Success,
    ]);

    login.begin("ana").unwrap();
    assert_eq!(
        login.step(),
        &Step::Asking {
            prompt: "Password: ".into(),
            secret: true
        }
    );
    login.answer("hunter2").unwrap();
    assert_eq!(login.step(), &Step::Ready);
    login.start(&session()).unwrap();
    assert_eq!(login.step(), &Step::Started);

    assert_eq!(
        login.backend.seen,
        [
            Request::CreateSession {
                username: "ana".into()
            },
            Request::PostAuthMessageResponse {
                response: Some("hunter2".into())
            },
            Request::StartSession {
                cmd: vec!["niri-session".into()],
                env: session().env(),
            },
        ]
    );
}

#[test]
fn a_question_that_is_shown_is_not_a_secret() {
    let mut login = login(vec![ask(MessageKind::Visible, "Code: ")]);

    login.begin("ana").unwrap();

    assert_eq!(
        login.step(),
        &Step::Asking {
            prompt: "Code: ".into(),
            secret: false
        }
    );
}

#[test]
fn messages_that_ask_nothing_are_told_and_answered_with_nothing() {
    let mut login = login(vec![
        ask(MessageKind::Info, "Touch the key"),
        ask(MessageKind::Error, "Careful"),
        ask(MessageKind::Secret, "Password: "),
    ]);

    login.begin("ana").unwrap();

    assert_eq!(
        login.notes(),
        [
            Note::Pam {
                text: "Touch the key".into(),
                error: false
            },
            Note::Pam {
                text: "Careful".into(),
                error: true
            },
        ]
    );
    assert!(matches!(login.step(), Step::Asking { .. }));
    let nothing = Request::PostAuthMessageResponse { response: None };
    assert_eq!(
        login.backend.seen.iter().filter(|r| **r == nothing).count(),
        2
    );
}

#[test]
fn a_wrong_password_is_told_and_the_login_starts_over() {
    let mut login = login(vec![
        ask(MessageKind::Secret, "Password: "),
        refusal(ErrorKind::AuthError, "pam_authenticate failed"),
    ]);
    login.begin("ana").unwrap();

    login.answer("wrong").unwrap();

    assert_eq!(login.step(), &Step::User);
    assert_eq!(login.notes(), [Note::Rejected]);
    assert_eq!(login.backend.seen.last(), Some(&Request::CancelSession));
}

#[test]
fn another_refusal_is_told_in_the_words_of_greetd_without_control_characters() {
    let mut login = login(vec![refusal(ErrorKind::Error, "no \u{1b}[31mway")]);

    login.begin("ana").unwrap();

    assert_eq!(
        login.notes(),
        [Note::Failed(Failure::Words("no [31mway".into()))]
    );
    assert_eq!(login.step(), &Step::User);
}

#[test]
fn a_name_that_cannot_be_one_is_not_sent() {
    for user in ["", "a\nb", "\u{1b}", &"a".repeat(MAX_USER + 1)] {
        let mut login = login(vec![]);

        login.begin(user).unwrap();

        assert_eq!(login.notes(), [Note::BadUser], "{user:?}");
        assert!(login.backend.seen.is_empty());
    }
}

#[test]
fn what_is_asked_is_shown_without_control_characters() {
    let mut login = login(vec![ask(MessageKind::Secret, "Pass\u{7}word\u{1b}[2J: ")]);

    login.begin("ana").unwrap();

    assert_eq!(
        login.step(),
        &Step::Asking {
            prompt: "Password[2J: ".into(),
            secret: true
        }
    );
}

#[test]
fn an_answer_is_cut_to_the_limit() {
    let mut login = login(vec![ask(MessageKind::Secret, "Password: ")]);
    login.begin("ana").unwrap();

    login.answer(&"p".repeat(MAX_ANSWER + 50)).unwrap();

    let Some(Request::PostAuthMessageResponse {
        response: Some(sent),
    }) = login.backend.seen.last()
    else {
        panic!("no answer was sent");
    };
    assert_eq!(sent.len(), MAX_ANSWER);
}

#[test]
fn nothing_happens_out_of_turn() {
    let mut login = login(vec![]);

    login.answer("x").unwrap();
    login.start(&session()).unwrap();

    assert_eq!(login.step(), &Step::User);
    assert!(login.backend.seen.is_empty());
}

#[test]
fn a_session_that_greetd_refuses_to_start_starts_the_login_over() {
    let mut login = login(vec![
        Response::Success,
        refusal(ErrorKind::Error, "cannot execute"),
    ]);
    login.begin("ana").unwrap();

    login.start(&session()).unwrap();

    assert_eq!(login.step(), &Step::User);
    assert_eq!(
        login.notes(),
        [Note::Failed(Failure::Words("cannot execute".into()))]
    );
}

#[test]
fn cancelling_goes_back_to_the_name_and_a_started_session_cannot_be_cancelled() {
    let mut login = login(vec![ask(MessageKind::Secret, "Password: ")]);
    login.begin("ana").unwrap();

    login.cancel();
    assert_eq!(login.step(), &Step::User);

    login.begin("ana").unwrap();
    login.answer("x").unwrap();
    login.start(&session()).unwrap();
    assert_eq!(login.step(), &Step::Started);
    let asked = login.backend.seen.len();
    login.cancel();
    assert_eq!(login.step(), &Step::Started);
    assert_eq!(login.backend.seen.len(), asked, "nothing was sent");
}

#[test]
fn a_greetd_that_never_stops_sending_messages_is_cut_off() {
    let mut login = login(vec![ask(MessageKind::Info, "again"); 100]);

    login.begin("ana").unwrap();

    assert_eq!(login.step(), &Step::User);
    assert_eq!(login.notes().len(), MAX_MESSAGES + 1);
    assert!(matches!(login.notes().last(), Some(Note::Failed(_))));
}

#[test]
fn a_broken_connection_is_an_error_for_the_screen_to_deal_with() {
    struct Broken;
    impl Greetd for Broken {
        fn call(&mut self, _: &Request) -> io::Result<Response> {
            Err(io::Error::other("gone"))
        }
    }

    assert!(Login::new(Broken).begin("ana").is_err());
}
