//! The login against the PAM module of the tests, which the real `libpam` runs: what stock
//! modules cannot do without root. It asks for a password, says things, asks a visible question
//! and writes down each call and the cleanup of the handle with the status `pam_end` gave it.

use std::{cell::RefCell, ffi::CString, fs, path::PathBuf, rc::Rc};

use super::*;
use crate::{
    AccountKind, Kind, Reply, Secret, Style,
    testing::{Scratch, build_module},
};

type Asked = Rc<RefCell<Vec<(Style, Vec<u8>)>>>;

/// Answers every question with `answer` (or cancels if there is none), says `Nothing` to every
/// message, and records what it was asked.
struct Answering {
    answer: Option<Vec<u8>>,
    asked: Asked,
}

impl Conversation for Answering {
    fn ask(&mut self, style: Style, text: &[u8]) -> Reply {
        self.asked.borrow_mut().push((style, text.to_vec()));
        match (&self.answer, style.asks()) {
            (_, false) => Reply::Nothing,
            (Some(bytes), true) => Reply::Answer(Secret::from_bytes(bytes).unwrap()),
            (None, true) => Reply::Cancel,
        }
    }
}

struct Setup {
    scratch: Scratch,
    log: PathBuf,
    asked: Asked,
}

/// A service `t` that runs the module in every stack with these arguments.
fn setup(arguments: &str) -> Setup {
    let scratch = Scratch::new("module");
    let module = build_module(&scratch);
    let log = scratch.root().join("log");
    let line = |stack: &str| {
        format!(
            "{stack} required {} {arguments} log={}\n",
            module.display(),
            log.display()
        )
    };
    let service = [line("auth"), line("account"), line("session")].concat();
    scratch.write("t", &service, 0o644);
    Setup {
        scratch,
        log,
        asked: Rc::default(),
    }
}

fn login(s: &Setup, user: &str, answer: Option<&[u8]>) -> Login<Fresh> {
    let confdir = CString::new(s.scratch.root().to_str().unwrap()).unwrap();
    let conversation = Answering {
        answer: answer.map(<[u8]>::to_vec),
        asked: Rc::clone(&s.asked),
    };
    Raw::start_in(
        &confdir,
        &Service::new("t").unwrap(),
        &UserName::new(user).unwrap(),
        Box::new(conversation),
    )
    .map(Login::from_raw)
    .unwrap()
}

/// What the module wrote down, in order.
fn events(s: &Setup) -> Vec<String> {
    fs::read_to_string(&s.log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn asked(s: &Setup) -> Vec<(Style, String)> {
    s.asked
        .borrow()
        .iter()
        .map(|(style, text)| (*style, String::from_utf8_lossy(text).into_owned()))
        .collect()
}

const PASSWORD: &[u8] = b"hunter2";

#[test]
fn a_right_password_logs_in_and_the_question_arrives_as_pam_asked_it() {
    let s = setup("password=hunter2");

    login(&s, "ana", Some(PASSWORD)).authenticate().unwrap();

    assert_eq!(asked(&s), [(Style::Hidden, "Password: ".to_owned())]);
}

#[test]
fn a_wrong_password_is_rejected_and_pam_end_is_told_which_failure_it_was() {
    let s = setup("password=hunter2");

    let failure = login(&s, "ana", Some(b"nope"))
        .authenticate()
        .err()
        .unwrap();

    assert_eq!((failure.kind(), failure.code()), (Kind::Rejected, 7));
    // The login is gone, and `pam_end` ran with the code of the failure.
    assert_eq!(events(&s), ["authenticate", "cleanup 7"]);
}

#[test]
fn an_unknown_user_is_the_same_rejection_as_a_wrong_password() {
    let s = setup("password=hunter2 user=ana");
    let wrong = login(&s, "ana", Some(b"nope"))
        .authenticate()
        .err()
        .unwrap();
    let unknown = login(&s, "bob", Some(PASSWORD))
        .authenticate()
        .err()
        .unwrap();

    assert_eq!(wrong.kind(), unknown.kind());
    assert_eq!(wrong.to_string(), unknown.to_string());
    assert_ne!(
        wrong.code(),
        unknown.code(),
        "the journal can still tell them apart"
    );
}

#[test]
fn messages_reach_the_conversation_in_order_before_the_question() {
    let s = setup("password=hunter2 info=2 error=1");

    login(&s, "ana", Some(PASSWORD)).authenticate().unwrap();

    let text = |style, text: &str| (style, text.to_owned());
    assert_eq!(
        asked(&s),
        [
            text(Style::Info, "info 0"),
            text(Style::Info, "info 1"),
            text(Style::Error, "error 0"),
            text(Style::Hidden, "Password: "),
        ]
    );
}

#[test]
fn a_visible_question_arrives_as_visible() {
    let s = setup("code=123456");

    login(&s, "ana", Some(b"123456")).authenticate().unwrap();

    assert_eq!(asked(&s), [(Style::Visible, "Code: ".to_owned())]);
}

#[test]
fn a_cancel_ends_the_step_as_a_failure_of_the_conversation() {
    let s = setup("password=hunter2");

    let failure = login(&s, "ana", None).authenticate().err().unwrap();

    assert_eq!((failure.kind(), failure.code()), (Kind::Unavailable, 19));
    assert_eq!(events(&s), ["authenticate", "cleanup 19"]);
}

#[test]
fn an_answer_with_a_nul_never_reaches_pam() {
    let s = setup("password=hunter2");

    let failure = login(&s, "ana", Some(b"hun\0ter2"))
        .authenticate()
        .err()
        .unwrap();

    assert_eq!((failure.kind(), failure.code()), (Kind::Unavailable, 19));
}

#[test]
fn the_longest_answer_goes_through_pam() {
    let long = "p".repeat(crate::MAX_SECRET);
    let s = setup(&format!("password={long}"));

    login(&s, "ana", Some(long.as_bytes()))
        .authenticate()
        .unwrap();
}

#[test]
fn the_handle_is_ended_when_a_login_is_dropped_after_authenticating() {
    let s = setup("password=hunter2");

    drop(login(&s, "ana", Some(PASSWORD)).authenticate().unwrap());

    assert_eq!(events(&s), ["authenticate", "cleanup 0"]);
}

#[test]
fn a_whole_login_calls_what_login_and_openssh_call_in_that_order() {
    let s = setup("password=hunter2");

    let session = login(&s, "ana", Some(PASSWORD))
        .authenticate()
        .unwrap()
        .check_account()
        .unwrap()
        .open_session()
        .unwrap();
    session.close().unwrap();

    // `setcred` with 2 is ESTABLISH_CRED and with 8 REINITIALIZE_CRED, around `open_session`;
    // closing deletes them with 4 and the silent bit (0x8000).
    assert_eq!(
        events(&s),
        [
            "authenticate",
            "acct_mgmt",
            "setcred 2",
            "open_session",
            "setcred 8",
            "close_session",
            "setcred 32772",
            "cleanup 0",
        ]
    );
}

#[test]
fn credentials_that_fail_to_be_reinitialized_are_rolled_back_and_pam_end_is_told_why() {
    let s = setup("password=hunter2 fail_setcred=8");
    let authorized = login(&s, "ana", Some(PASSWORD))
        .authenticate()
        .unwrap()
        .check_account()
        .unwrap();

    let failure = authorized.open_session().err().unwrap();

    assert_eq!((failure.kind(), failure.code()), (Kind::Unavailable, 17));
    // The session that was open is closed and the credentials deleted, and `pam_end` is given
    // the failure, not the success of the cleanup that followed it.
    assert_eq!(
        events(&s),
        [
            "authenticate",
            "acct_mgmt",
            "setcred 2",
            "open_session",
            "setcred 8",
            "close_session",
            "setcred 32772",
            "cleanup 17",
        ]
    );
}

#[test]
fn credentials_that_fail_to_be_established_open_and_delete_nothing() {
    let s = setup("password=hunter2 fail_setcred=2");
    let authorized = login(&s, "ana", Some(PASSWORD))
        .authenticate()
        .unwrap()
        .check_account()
        .unwrap();

    let failure = authorized.open_session().err().unwrap();

    assert_eq!(failure.code(), 17);
    assert_eq!(
        events(&s),
        ["authenticate", "acct_mgmt", "setcred 2", "cleanup 17"]
    );
}

#[test]
fn an_account_that_expired_or_needs_a_new_password_is_told_apart_after_the_user_is_in() {
    for (argument, kind) in [
        ("account=expired", AccountKind::Expired),
        ("account=new_authtok", AccountKind::MustChangePassword),
    ] {
        let s = setup(&format!("password=hunter2 {argument}"));
        let authenticated = login(&s, "ana", Some(PASSWORD)).authenticate().unwrap();

        let failure = authenticated.check_account().err().unwrap();

        assert_eq!(failure.kind(), kind, "{argument}");
    }
}
