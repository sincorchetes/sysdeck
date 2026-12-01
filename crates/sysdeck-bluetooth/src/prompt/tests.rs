use super::*;
use crate::agent::MAX_PASSKEY;

fn named(path: &str) -> String {
    format!("<{path}>")
}

fn asking(ask: Ask) -> (Prompt, oneshot::Receiver<Answer>) {
    let (reply, answer) = oneshot::channel();
    let request = Request {
        ask,
        reply: Some(reply),
    };
    (Prompt::from_request(request, named).unwrap(), answer)
}

fn showing(ask: Ask) -> Prompt {
    Prompt::from_request(Request { ask, reply: None }, named).unwrap()
}

fn type_in(prompt: &mut Prompt, text: &str) {
    for c in text.chars() {
        assert_eq!(prompt.handle_key(KeyCode::Char(c)), Outcome::Open);
    }
}

fn confirm() -> (Prompt, oneshot::Receiver<Answer>) {
    asking(Ask::Confirm {
        device: "/d".into(),
        passkey: 123_456,
    })
}

#[test]
fn each_request_becomes_its_question_with_the_name_of_the_device() {
    let (prompt, _) = confirm();
    assert_eq!(prompt.device, "</d>");
    assert_eq!(prompt.kind, Kind::Confirm(123_456));
    assert!(prompt.is_waited_on());

    let cases = [
        (
            Ask::Authorize {
                device: "/d".into(),
            },
            Kind::Authorize,
        ),
        (
            Ask::Pin {
                device: "/d".into(),
            },
            Kind::Pin(String::new()),
        ),
        (
            Ask::Passkey {
                device: "/d".into(),
            },
            Kind::Passkey(String::new()),
        ),
    ];
    for (ask, kind) in cases {
        assert_eq!(asking(ask).0.kind, kind);
    }
    let shown = showing(Ask::ShowPin {
        device: "/d".into(),
        pin: "0000".into(),
    });
    assert_eq!(shown.kind, Kind::ShowPin("0000".into()));
    assert!(!shown.is_waited_on());
    let passkey = showing(Ask::ShowPasskey {
        device: "/d".into(),
        passkey: 42,
        entered: 2,
    });
    assert_eq!(
        passkey.kind,
        Kind::ShowPasskey {
            passkey: 42,
            entered: 2
        }
    );
}

#[test]
fn the_request_that_only_takes_a_question_away_is_not_a_question() {
    let request = Request {
        ask: Ask::Cancel,
        reply: None,
    };
    assert!(Prompt::from_request(request, named).is_none());
}

#[test]
fn a_yes_or_an_enter_confirms_and_a_no_or_an_escape_refuses() {
    for (key, wanted) in [
        (KeyCode::Char('y'), Answer::Yes),
        (KeyCode::Enter, Answer::Yes),
        (KeyCode::Char('n'), Answer::No),
        (KeyCode::Esc, Answer::No),
    ] {
        let (mut prompt, mut answer) = confirm();
        assert_eq!(prompt.handle_key(key), Outcome::Answered, "{key:?}");
        assert_eq!(answer.try_recv().unwrap(), wanted, "{key:?}");
    }
}

#[test]
fn any_other_key_leaves_a_yes_or_no_question_open() {
    let (mut prompt, mut answer) = confirm();
    for key in [
        KeyCode::Char('Y'),
        KeyCode::Char('x'),
        KeyCode::Tab,
        KeyCode::Down,
    ] {
        assert_eq!(prompt.handle_key(key), Outcome::Open, "{key:?}");
    }
    assert!(answer.try_recv().is_err(), "nothing was answered");
}

#[test]
fn authorizing_is_answered_the_same_way() {
    let (mut prompt, mut answer) = asking(Ask::Authorize {
        device: "/d".into(),
    });
    assert_eq!(prompt.handle_key(KeyCode::Char('y')), Outcome::Answered);
    assert_eq!(answer.try_recv().unwrap(), Answer::Yes);
}

#[test]
fn a_pin_is_typed_corrected_and_sent_with_enter() {
    let (mut prompt, mut answer) = asking(Ask::Pin {
        device: "/d".into(),
    });
    type_in(&mut prompt, "12x4");
    assert_eq!(prompt.handle_key(KeyCode::Backspace), Outcome::Open);
    type_in(&mut prompt, "3");
    assert_eq!(prompt.kind, Kind::Pin("12x3".into()));
    assert_eq!(prompt.handle_key(KeyCode::Enter), Outcome::Answered);
    assert_eq!(answer.try_recv().unwrap(), Answer::Pin("12x3".into()));
}

#[test]
fn a_pin_may_have_spaces_but_never_control_characters_or_more_than_sixteen() {
    let (mut prompt, _answer) = asking(Ask::Pin {
        device: "/d".into(),
    });
    type_in(&mut prompt, "a b");
    for key in [
        KeyCode::Char('\u{1b}'),
        KeyCode::Char('\n'),
        KeyCode::Char('\u{e9}'),
        KeyCode::Tab,
    ] {
        assert_eq!(prompt.handle_key(key), Outcome::Open);
    }
    assert_eq!(prompt.kind, Kind::Pin("a b".into()));
    type_in(&mut prompt, &"z".repeat(30));
    let Kind::Pin(text) = &prompt.kind else {
        panic!("still a PIN");
    };
    assert_eq!(text.len(), MAX_PIN);
}

#[test]
fn an_empty_pin_is_not_sent_and_escape_refuses() {
    let (mut prompt, mut answer) = asking(Ask::Pin {
        device: "/d".into(),
    });
    assert_eq!(prompt.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(prompt.handle_key(KeyCode::Backspace), Outcome::Open);
    assert!(answer.try_recv().is_err());
    assert_eq!(prompt.handle_key(KeyCode::Esc), Outcome::Answered);
    assert_eq!(answer.try_recv().unwrap(), Answer::No);
}

#[test]
fn a_passkey_takes_digits_only_up_to_six() {
    let (mut prompt, mut answer) = asking(Ask::Passkey {
        device: "/d".into(),
    });
    type_in(&mut prompt, "12");
    for key in [KeyCode::Char('a'), KeyCode::Char('-'), KeyCode::Char(' ')] {
        assert_eq!(prompt.handle_key(key), Outcome::Open);
    }
    type_in(&mut prompt, "345678");
    assert_eq!(prompt.kind, Kind::Passkey("123456".into()));
    assert_eq!(prompt.handle_key(KeyCode::Enter), Outcome::Answered);
    assert_eq!(answer.try_recv().unwrap(), Answer::Passkey(123_456));
}

#[test]
fn a_passkey_keeps_its_leading_zeros_as_a_number_and_stays_within_the_limit() {
    let (mut prompt, mut answer) = asking(Ask::Passkey {
        device: "/d".into(),
    });
    type_in(&mut prompt, "000042");
    prompt.handle_key(KeyCode::Enter);
    assert_eq!(answer.try_recv().unwrap(), Answer::Passkey(42));
    let (mut prompt, mut answer) = asking(Ask::Passkey {
        device: "/d".into(),
    });
    type_in(&mut prompt, "999999");
    prompt.handle_key(KeyCode::Enter);
    assert_eq!(answer.try_recv().unwrap(), Answer::Passkey(MAX_PASSKEY));
}

#[test]
fn an_empty_passkey_is_not_sent_and_a_correction_removes_the_last_digit() {
    let (mut prompt, mut answer) = asking(Ask::Passkey {
        device: "/d".into(),
    });
    assert_eq!(prompt.handle_key(KeyCode::Enter), Outcome::Open);
    type_in(&mut prompt, "12");
    prompt.handle_key(KeyCode::Backspace);
    assert_eq!(prompt.kind, Kind::Passkey("1".into()));
    assert_eq!(prompt.handle_key(KeyCode::Esc), Outcome::Answered);
    assert_eq!(answer.try_recv().unwrap(), Answer::No);
}

#[test]
fn a_code_to_type_on_the_device_can_only_be_escaped_from() {
    let mut pin = showing(Ask::ShowPin {
        device: "/d".into(),
        pin: "0000".into(),
    });
    let mut passkey = showing(Ask::ShowPasskey {
        device: "/d".into(),
        passkey: 1,
        entered: 0,
    });
    for prompt in [&mut pin, &mut passkey] {
        for key in [KeyCode::Enter, KeyCode::Char('y'), KeyCode::Char('n')] {
            assert_eq!(prompt.handle_key(key), Outcome::Open);
        }
        assert_eq!(prompt.handle_key(KeyCode::Esc), Outcome::CancelPairing);
    }
}

#[test]
fn answering_when_nobody_waits_does_nothing() {
    let mut shown = showing(Ask::ShowPin {
        device: "/d".into(),
        pin: "0".into(),
    });
    shown.answer(Answer::Yes);
    let (mut waited, answer) = confirm();
    drop(answer);
    waited.answer(Answer::Yes);
    assert!(!waited.is_waited_on());
}
