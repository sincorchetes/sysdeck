mod support;

use sysdeck_entry::protocol::{Event, Reason, Request};
use sysdeck_pam::Style;

use super::*;
use support::{Machine, Stays, run, run_keeping, run_without_keyring};

#[test]
fn a_session_is_described_opened_started_once_the_greeter_left_and_closed() {
    let done = run(Machine::default(), &[], Stays::No);

    assert_eq!(done.result.unwrap().code(), Some(0));
    assert_eq!(
        done.log,
        [
            "tty tty2",
            "env XDG_SESSION_TYPE=wayland",
            "env XDG_SESSION_DESKTOP=sway",
            "env XDG_SESSION_CLASS=user",
            "env XDG_SEAT=seat0",
            "env XDG_VTNR=2",
            "open",
            "run ana sway",
            "close",
        ]
    );
    assert_eq!(done.sent, [Event::Started]);
}

#[test]
fn root_gets_no_session_and_nothing_is_opened() {
    let machine = Machine {
        uid: 0,
        ..Machine::default()
    };

    let done = run(machine, &[], Stays::No);

    assert!(matches!(
        done.result,
        Err(SessionError::Account(AccountError::Root))
    ));
    assert_eq!(done.log, ["drop"]);
    assert_eq!(done.sent, [Event::Failed(Reason::AccountDenied)]);
}

#[test]
fn a_session_that_does_not_open_starts_nothing_and_the_greeter_is_told() {
    let machine = Machine {
        fails: Some("open"),
        ..Machine::default()
    };

    let done = run(machine, &[], Stays::No);

    assert!(matches!(done.result, Err(SessionError::Pam(_))));
    assert!(!done.log.iter().any(|line| line.starts_with("run")));
    assert_eq!(done.sent, [Event::Failed(Reason::Unavailable)]);
}

#[test]
fn a_greeter_that_stays_or_speaks_gets_no_session_and_the_pam_one_is_closed() {
    for (says, stays) in [(vec![], Stays::Yes), (vec![Request::Cancel], Stays::No)] {
        let done = run(Machine::default(), &says, stays);

        assert!(matches!(done.result, Err(SessionError::Greeter(_))));
        assert!(!done.log.iter().any(|line| line.starts_with("run")));
        assert_eq!(done.log.last().unwrap(), "drop");
    }
}

#[test]
fn a_greeter_that_cancels_while_pam_opens_gets_no_session() {
    let machine = Machine {
        says_on_open: Some((Style::Info, "Last login: today")),
        ..Machine::default()
    };

    let done = run(machine, &[Request::Cancel], Stays::No);

    assert!(matches!(done.result, Err(SessionError::Greeter(_))));
    assert!(!done.log.iter().any(|line| line.starts_with("run")));
    assert!(!done.sent.contains(&Event::Started));
}

#[test]
fn what_pam_says_while_it_opens_reaches_the_greeter() {
    let machine = Machine {
        says_on_open: Some((Style::Info, "Last login: today")),
        ..Machine::default()
    };

    let done = run(machine, &[Request::Answer(None)], Stays::No);

    assert!(done.result.is_ok());
    assert_eq!(
        done.sent,
        [
            Event::Notice {
                error: false,
                text: "Last login: today".into()
            },
            Event::Started
        ]
    );
}

/// Both fail after the greeter left, which the supervisor must not take for a crash of it.
#[test]
fn a_session_that_cannot_be_run_is_still_closed_and_so_is_one_that_fails_to_close() {
    let machine = Machine {
        fails: Some("run"),
        ..Machine::default()
    };
    let done = run(machine, &[], Stays::No);
    assert!(matches!(
        done.result,
        Err(SessionError::AfterGreeter(ref error)) if matches!(**error, SessionError::Launch(_))
    ));
    assert_eq!(done.log.last().unwrap(), "close");

    let machine = Machine {
        fails: Some("close"),
        ..Machine::default()
    };
    let done = run(machine, &[], Stays::No);
    assert!(matches!(
        done.result,
        Err(SessionError::AfterGreeter(ref error)) if matches!(**error, SessionError::Pam(_))
    ));
}

#[test]
fn the_seat_is_a_seat_and_one_of_the_virtual_terminals() {
    let seat = |args: &[&str]| Seat::from_args(args.iter().map(|a| (*a).to_owned()));
    let long = format!("seat{}", "x".repeat(60));
    let too_long = format!("{long}x");

    assert_eq!(
        seat(&["seat0", "1"]),
        Some(Seat {
            name: "seat0".into(),
            vt: 1
        })
    );
    assert!(seat(&["seat-a_b", "63"]).is_some());
    assert!(seat(&[&long, "2"]).is_some());
    for wrong in [
        &[][..],
        &["seat0"],
        &["seat0", "0"],
        &["seat0", "64"],
        &["seat0", "x"],
        &["tty0", "1"],
        &["seat0 x", "1"],
        &[&too_long, "1"],
        &["seat0", "1", "more"],
    ] {
        assert_eq!(seat(wrong), None, "{wrong:?}");
    }
}

#[test]
fn each_error_says_what_failed() {
    let failure = Failure::check(sysdeck_pam::Step::Session, 14).unwrap_err();
    for (error, shown) in [
        (
            SessionError::Account(AccountError::Root),
            "nobody logs in as uid 0",
        ),
        (
            SessionError::Pam(failure),
            "the login service is not available (PAM code 14)",
        ),
        (SessionError::Value(InvalidName::Empty), "the name is empty"),
        (
            SessionError::Greeter(ProtocolError::Oversized),
            "the greeter did not leave: a message is longer than 65536 bytes",
        ),
        (
            SessionError::Launch(io::Error::other("no helper")),
            "the session could not be run: no helper",
        ),
        (
            SessionError::AfterGreeter(Box::new(SessionError::Value(InvalidName::Empty))),
            "the name is empty",
        ),
    ] {
        assert_eq!(error.to_string(), shown);
    }
}

#[test]
fn the_password_is_handed_over_once_the_session_is_open_and_before_it_runs() {
    let done = run_keeping(Machine::default(), &[], Stays::No, Some(b"hunter2"), false);
    assert!(done.result.is_ok());
    let give = done
        .log
        .iter()
        .position(|line| line == "give ana 7")
        .unwrap();
    let open = done.log.iter().position(|line| line == "open").unwrap();
    let run = done
        .log
        .iter()
        .position(|line| line == "run ana sway")
        .unwrap();
    assert!(open < give && give < run, "{:?}", done.log);
    assert_eq!(done.log.last().map(String::as_str), Some("close"));
}

#[test]
fn nothing_is_handed_over_without_a_way_to_or_without_a_password() {
    let none = run_without_keyring(Machine::default(), &[], Stays::No, Some(b"hunter2"));
    assert!(none.result.is_ok());
    assert!(!none.log.iter().any(|line| line.starts_with("give")));
    let none = run_keeping(Machine::default(), &[], Stays::No, None, false);
    assert!(!none.log.iter().any(|line| line.starts_with("give")));
}

#[test]
fn a_hand_over_that_fails_does_not_keep_the_user_out() {
    let done = run_keeping(Machine::default(), &[], Stays::No, Some(b"hunter2"), true);
    assert_eq!(done.result.unwrap().code(), Some(0));
    assert!(done.log.contains(&"give ana 7".to_owned()));
    assert!(done.log.contains(&"run ana sway".to_owned()));
    assert_eq!(done.log.last().map(String::as_str), Some("close"));
}

#[test]
fn a_session_that_does_not_open_gets_no_password_and_neither_does_root() {
    let machine = Machine {
        fails: Some("open"),
        ..Machine::default()
    };
    let done = run_keeping(machine, &[], Stays::No, Some(b"hunter2"), false);
    assert!(!done.log.iter().any(|line| line.starts_with("give")));
    let machine = Machine {
        uid: 0,
        ..Machine::default()
    };
    let done = run_keeping(machine, &[], Stays::No, Some(b"hunter2"), false);
    assert!(!done.log.iter().any(|line| line.starts_with("give")));
}
