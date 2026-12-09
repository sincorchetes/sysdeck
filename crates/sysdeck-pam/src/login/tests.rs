//! The states of a login against the real `libpam`, with no root: a folder of services made by the
//! test (`pam_start_confdir`) and stock modules. `pam_permit` and `pam_deny` say yes and no, and
//! `pam_exec` runs a script at `open_session` and `close_session` that writes down which, so a
//! test can see that the session was closed. Prompts are not here: the modules that ask for a
//! password are in the next change.

use std::{cell::Cell, ffi::CString, fs, path::PathBuf, rc::Rc};

use super::*;
use crate::{AccountKind, Kind, Reply, Style, testing::Scratch};

/// Cancels whatever it is asked, and counts the questions.
struct Never(Rc<Cell<usize>>);

impl Conversation for Never {
    fn ask(&mut self, _: Style, _: &[u8]) -> Reply {
        self.0.set(self.0.get() + 1);
        Reply::Cancel
    }
}

struct Fixture {
    scratch: Scratch,
    log: PathBuf,
    questions: Rc<Cell<usize>>,
}

/// A service called `t` with these lines, and a script that records `open_session` and
/// `close_session` when `{recorder}` is in them.
fn fixture(lines: &str) -> Fixture {
    let scratch = Scratch::new("login");
    let log = scratch.root().join("log");
    let script = scratch.write(
        "record.sh",
        &format!("#!/bin/sh\necho \"$PAM_TYPE\" >> '{}'\n", log.display()),
        0o755,
    );
    let service = lines.replace(
        "{recorder}",
        &format!("pam_exec.so quiet {}", script.display()),
    );
    scratch.write("t", &service, 0o644);
    Fixture {
        scratch,
        log,
        questions: Rc::default(),
    }
}

fn start_service(f: &Fixture, service: &str, user: &str) -> Result<Login<Fresh>, Failure> {
    let confdir = CString::new(f.scratch.root().to_str().unwrap()).unwrap();
    Raw::start_in(
        &confdir,
        &Service::new(service).unwrap(),
        &UserName::new(user).unwrap(),
        Box::new(Never(Rc::clone(&f.questions))),
    )
    .map(Login::from_raw)
}

fn start(f: &Fixture) -> Login<Fresh> {
    start_service(f, "t", "ana").unwrap()
}

/// What the script wrote down, in order.
fn recorded(f: &Fixture) -> Vec<String> {
    fs::read_to_string(&f.log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

const PERMIT: &str = "auth required pam_permit.so\naccount required pam_permit.so\nsession required pam_permit.so\nsession required {recorder}\n";

fn authorized(f: &Fixture) -> Login<Authorized> {
    start(f).authenticate().unwrap().check_account().unwrap()
}

#[test]
fn a_login_goes_through_every_state_and_the_session_is_closed_on_request() {
    let f = fixture(PERMIT);

    let authenticated = start(&f).authenticate().unwrap();
    assert_eq!(authenticated.user().unwrap().as_str(), "ana");
    let authorized = authenticated.check_account().unwrap();
    assert_eq!(authorized.user().unwrap().as_str(), "ana");
    let session = authorized.open_session().unwrap();
    assert_eq!(session.user().unwrap().as_str(), "ana");
    assert_eq!(recorded(&f), ["open_session"]);

    session.close().unwrap();

    assert_eq!(recorded(&f), ["open_session", "close_session"]);
    assert_eq!(f.questions.get(), 0, "permit asks nothing");
}

#[test]
fn dropping_an_open_session_closes_it() {
    let f = fixture(PERMIT);

    drop(authorized(&f).open_session().unwrap());

    assert_eq!(recorded(&f), ["open_session", "close_session"]);
}

#[test]
fn a_login_dropped_before_a_session_closes_nothing() {
    let f = fixture(PERMIT);

    drop(start(&f));
    drop(start(&f).authenticate().unwrap());
    drop(start(&f).authenticate().unwrap().check_account().unwrap());

    assert!(recorded(&f).is_empty());
}

#[test]
fn a_user_that_pam_refuses_is_rejected_with_the_code_kept_for_the_journal() {
    let f = fixture("auth required pam_deny.so\n");

    let failure = start(&f).authenticate().err().unwrap();

    assert_eq!(failure.kind(), Kind::Rejected);
    assert_eq!(failure.code(), 7, "PAM_AUTH_ERR");
    assert!(
        !failure.to_string().contains('7'),
        "the user is not told the code"
    );
}

#[test]
fn an_account_that_pam_refuses_is_denied() {
    let f = fixture("auth required pam_permit.so\naccount required pam_deny.so\n");

    let failure = start(&f)
        .authenticate()
        .unwrap()
        .check_account()
        .err()
        .unwrap();

    assert_eq!(failure.kind(), AccountKind::Denied);
}

#[test]
fn a_session_that_fails_to_open_is_an_error_and_is_not_closed() {
    let f = fixture(
        "auth required pam_permit.so\naccount required pam_permit.so\nsession required {recorder}\nsession required pam_deny.so\n",
    );

    let failure = authorized(&f).open_session().err().unwrap();

    assert_eq!(failure.kind(), Kind::Unavailable);
    assert_eq!(failure.code(), 14, "PAM_SESSION_ERR");
    // The recorder opened and then the next module said no; nothing was open to close.
    assert_eq!(recorded(&f), ["open_session"]);
}

#[test]
fn a_service_that_is_not_configured_lets_nobody_in() {
    let f = fixture(PERMIT);

    let result = start_service(&f, "missing", "ana").and_then(Login::authenticate);

    // How it fails is libpam's: with no modules at all it answers `PAM_PERM_DENIED` (its
    // `PAM_MUST_FAIL_CODE`), which looks like a rejection, and the code in the journal is what
    // tells a missing configuration from a user who is refused. What matters is that it fails.
    assert!(result.is_err());
}

#[test]
fn a_login_is_closed_by_a_panic_too() {
    let f = fixture(PERMIT);
    let session = authorized(&f).open_session().unwrap();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _session = session;
        panic!("the code that held the session broke");
    }));

    assert!(result.is_err());
    assert_eq!(recorded(&f), ["open_session", "close_session"]);
}
