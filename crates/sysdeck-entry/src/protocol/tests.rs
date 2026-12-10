use std::fmt::Debug;

use sysdeck_pam::{MAX_SECRET, Secret};

use super::*;

mod limits;

// The type bytes, as they are on the wire.
const HELLO: u8 = 1;
const BEGIN: u8 = 3;
const ANSWER: u8 = 4;
const START: u8 = 5;
const CANCEL: u8 = 6;
const EVENT_PROMPT: u8 = 3;

fn request_bytes(request: &Request) -> Vec<u8> {
    let mut out = vec![];
    request.write(&mut out).unwrap();
    out
}

fn event_bytes(event: &Event) -> Vec<u8> {
    let mut out = vec![];
    event.write(&mut out).unwrap();
    out
}

fn request(bytes: &[u8]) -> Result<Request, ProtocolError> {
    Request::read(&mut &bytes[..])
}

fn event(bytes: &[u8]) -> Result<Event, ProtocolError> {
    Event::read(&mut &bytes[..])
}

/// A message as it goes on the wire: its length, then the payload.
fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = u32::try_from(payload.len()).unwrap().to_be_bytes().to_vec();
    out.extend_from_slice(payload);
    out
}

/// Why a result is `Malformed`; anything else fails the test.
fn malformed<T: Debug>(result: Result<T, ProtocolError>) -> &'static str {
    match result {
        Err(ProtocolError::Malformed(why)) => why,
        other => panic!("expected a malformed message, got {other:?}"),
    }
}

fn answer_bytes(request: &Request) -> Vec<u8> {
    match request {
        Request::Answer(Some(secret)) => secret.as_bytes().to_vec(),
        other => panic!("not an answer: {other:?}"),
    }
}

fn info(id: &str, name: &str) -> SessionInfo {
    SessionInfo {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

#[test]
fn every_request_survives_the_trip() {
    assert!(matches!(
        request(&request_bytes(&Request::Hello { version: 7 })).unwrap(),
        Request::Hello { version: 7 }
    ));
    assert!(matches!(
        request(&request_bytes(&Request::ListSessions)).unwrap(),
        Request::ListSessions
    ));
    assert!(matches!(
        request(&request_bytes(&Request::Begin { user: "ana".into() })).unwrap(),
        Request::Begin { user } if user == "ana"
    ));
    assert!(matches!(
        request(&request_bytes(&Request::Answer(None))).unwrap(),
        Request::Answer(None)
    ));
    assert!(matches!(
        request(&request_bytes(&Request::Start { session: "niri".into() })).unwrap(),
        Request::Start { session } if session == "niri"
    ));
    assert!(matches!(
        request(&request_bytes(&Request::Cancel)).unwrap(),
        Request::Cancel
    ));
}

#[test]
fn every_event_survives_the_trip() {
    let events = [
        Event::Hello { version: VERSION },
        Event::Sessions(vec![info("niri", "Niri"), info("sway", "Sway \u{e9}")]),
        Event::Sessions(vec![]),
        Event::Prompt {
            secret: true,
            text: "Password:".into(),
        },
        Event::Prompt {
            secret: false,
            text: String::new(),
        },
        Event::Notice {
            error: true,
            text: "Account expires soon".into(),
        },
        Event::Ready,
        Event::Rejected,
        Event::Failed(Reason::MustChangePassword),
        Event::Failed(Reason::AccountExpired),
        Event::Failed(Reason::AccountDenied),
        Event::Failed(Reason::Unavailable),
        Event::Failed(Reason::UnknownSession),
        Event::Started,
    ];
    for original in events {
        assert_eq!(event(&event_bytes(&original)).unwrap(), original);
    }
}

#[test]
fn an_answer_goes_as_its_bytes_and_nothing_else() {
    let sent = request_bytes(&Request::Answer(Some(
        Secret::from_bytes(b"hunter2").unwrap(),
    )));
    // Length 11 = type, flag, two of length and seven of secret.
    assert_eq!(
        sent,
        [
            0, 0, 0, 11, ANSWER, 1, 0, 7, b'h', b'u', b'n', b't', b'e', b'r', b'2'
        ]
    );
    assert_eq!(answer_bytes(&request(&sent).unwrap()), b"hunter2");
}

#[test]
fn an_empty_message_an_unknown_one_and_one_with_bytes_left_are_refused() {
    assert_eq!(malformed(request(&frame(&[]))), "an empty message");
    assert_eq!(malformed(request(&frame(&[99]))), "an unknown message");
    assert_eq!(malformed(event(&frame(&[99]))), "an unknown message");
    assert_eq!(
        malformed(request(&frame(&[CANCEL, 0]))),
        "bytes left after the message"
    );
    assert_eq!(
        malformed(event(&frame(&[5, 0]))),
        "bytes left after the message"
    );
}

#[test]
fn a_message_that_ends_early_is_an_io_error_and_not_a_panic() {
    let cut = |bytes: &[u8]| match request(bytes) {
        Err(ProtocolError::Io(error)) => error.kind(),
        other => panic!("expected an io error, got {other:?}"),
    };
    assert_eq!(cut(&[0, 0]), std::io::ErrorKind::UnexpectedEof);
    // The length says ten bytes and there is one.
    assert_eq!(
        cut(&[0, 0, 0, 10, HELLO]),
        std::io::ErrorKind::UnexpectedEof
    );
}

#[test]
fn the_user_name_has_its_rules() {
    let begin = |user: &str| Request::Begin {
        user: user.to_owned(),
    };
    let mut sink = vec![];

    assert!(begin(&"u".repeat(MAX_USER)).write(&mut sink).is_ok());
    assert_eq!(
        malformed(begin(&"u".repeat(MAX_USER + 1)).write(&mut sink)),
        "a text that is too long"
    );
    assert_eq!(malformed(begin("").write(&mut sink)), "an empty user name");
    assert_eq!(
        malformed(begin("a\u{1b}b").write(&mut sink)),
        "a text with control characters"
    );

    // The same rules when it is the other side that sends it.
    assert_eq!(
        malformed(request(&frame(&[BEGIN, 0, 0]))),
        "an empty user name"
    );
    assert_eq!(
        malformed(request(&frame(&[BEGIN, 0, 2, 0xFF, 0xFE]))),
        "a text that is not UTF-8"
    );
    assert_eq!(
        malformed(request(&frame(&[BEGIN, 0, 2, b'a', 0x1b]))),
        "a text with control characters"
    );
}

#[test]
fn a_session_is_named_by_a_plain_id_and_never_by_a_command() {
    let longest = "x".repeat(MAX_ID);
    let too_long = "x".repeat(MAX_ID + 1);
    for good in ["niri", "gnome-wayland", "a.b_c-1", longest.as_str()] {
        assert!(valid_session_id(good), "{good}");
    }
    for bad in [
        "",
        "two words",
        "../etc",
        "a/b",
        "a;b",
        "a$(b)",
        "\u{e9}",
        too_long.as_str(),
    ] {
        assert!(!valid_session_id(bad), "{bad}");
        let mut sink = vec![];
        assert!(
            Request::Start {
                session: bad.to_owned()
            }
            .write(&mut sink)
            .is_err()
        );
    }
    let mut payload = vec![START, 0, 6];
    payload.extend_from_slice(b"a b/c;");
    assert_eq!(
        malformed(request(&frame(&payload))),
        "an id that cannot name a session"
    );
}

#[test]
fn a_flag_is_zero_or_one() {
    assert_eq!(
        malformed(request(&frame(&[ANSWER, 2]))),
        "a flag that is neither 0 nor 1"
    );
    assert_eq!(
        malformed(event(&frame(&[EVENT_PROMPT, 2, 0, 0]))),
        "a flag that is neither 0 nor 1"
    );
}

#[test]
fn a_message_is_read_exactly_so_the_next_one_follows() {
    let mut stream = request_bytes(&Request::Begin { user: "ana".into() });
    stream.extend(request_bytes(&Request::Cancel));
    let mut reader = &stream[..];

    assert!(matches!(
        Request::read(&mut reader).unwrap(),
        Request::Begin { .. }
    ));
    assert!(matches!(
        Request::read(&mut reader).unwrap(),
        Request::Cancel
    ));
    assert!(reader.is_empty());
}

#[test]
fn only_the_version_spoken_here_is_accepted() {
    assert!(expect_version(VERSION).is_ok());
    assert!(
        matches!(expect_version(VERSION + 1), Err(ProtocolError::UnsupportedVersion(v)) if v == VERSION + 1)
    );
}
