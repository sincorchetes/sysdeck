//! What is exactly at a limit goes, and what is one over it is refused, on both ends.

use super::*;

// The type bytes, as they are on the wire.
const EVENT_SESSIONS: u8 = 2;
const EVENT_FAILED: u8 = 7;

#[test]
fn an_answer_of_exactly_the_limit_goes_and_one_more_is_refused() {
    let full = Request::Answer(Some(Secret::from_bytes(&[5; MAX_SECRET]).unwrap()));
    assert_eq!(
        answer_bytes(&request(&request_bytes(&full)).unwrap()).len(),
        MAX_SECRET
    );

    let mut payload = vec![ANSWER, 1];
    payload.extend_from_slice(&u16::try_from(MAX_SECRET + 1).unwrap().to_be_bytes());
    payload.extend_from_slice(&[5; MAX_SECRET + 1]);
    assert_eq!(
        malformed(request(&frame(&payload))),
        "an answer that is too long"
    );
}

#[test]
fn a_message_longer_than_the_limit_is_refused_before_its_body_is_read() {
    // Only the header is there: reading the body would be an end of stream, not `Oversized`.
    for len in [u32::try_from(MAX_FRAME).unwrap() + 1, u32::MAX] {
        assert!(matches!(
            request(&len.to_be_bytes()),
            Err(ProtocolError::Oversized)
        ));
        assert!(matches!(
            event(&len.to_be_bytes()),
            Err(ProtocolError::Oversized)
        ));
    }
}

#[test]
fn a_message_is_from_one_byte_to_sixty_four_kibibytes() {
    assert_eq!(MAX_FRAME, 65_536);
    for len in [1, MAX_FRAME] {
        assert!(wire::frame_header(len).is_ok(), "{len}");
    }
    for len in [0, MAX_FRAME + 1] {
        assert!(
            matches!(wire::frame_header(len), Err(ProtocolError::Oversized)),
            "{len}"
        );
    }
}

#[test]
fn a_text_of_exactly_the_limit_is_read_and_a_longer_one_is_refused() {
    let full = Event::Prompt {
        secret: false,
        text: "t".repeat(MAX_TEXT),
    };
    assert_eq!(event(&event_bytes(&full)).unwrap(), full);

    for len in [MAX_TEXT + 1, MAX_TEXT + 2] {
        let mut payload = vec![EVENT_PROMPT, 0];
        payload.extend_from_slice(&u16::try_from(len).unwrap().to_be_bytes());
        payload.extend(std::iter::repeat_n(b't', len));
        assert_eq!(
            malformed(event(&frame(&payload))),
            "a text that is too long"
        );
    }
}

#[test]
fn the_list_of_sessions_has_its_limits() {
    let many = |n: usize| {
        (0..n)
            .map(|i| info(&format!("s{i}"), "Session"))
            .collect::<Vec<_>>()
    };
    let mut sink = vec![];

    let full = Event::Sessions(many(MAX_SESSIONS));
    assert_eq!(event(&event_bytes(&full)).unwrap(), full);
    assert_eq!(
        malformed(Event::Sessions(many(MAX_SESSIONS + 1)).write(&mut sink)),
        "too many sessions"
    );
    assert_eq!(
        malformed(Event::Sessions(vec![info("bad id", "x")]).write(&mut sink)),
        "an id that cannot name a session"
    );

    let count = u16::try_from(MAX_SESSIONS + 1).unwrap().to_be_bytes();
    assert_eq!(
        malformed(event(&frame(&[EVENT_SESSIONS, count[0], count[1]]))),
        "too many sessions"
    );
}

#[test]
fn a_reason_that_is_not_known_is_refused() {
    for code in [0, 6, 255] {
        assert_eq!(
            malformed(event(&frame(&[EVENT_FAILED, code]))),
            "an unknown reason"
        );
    }
}

#[test]
fn each_error_says_what_it_is() {
    let io = std::io::Error::other("gone");
    for (error, shown) in [
        (ProtocolError::Io(io), "gone"),
        (
            ProtocolError::Oversized,
            "a message is longer than 65536 bytes",
        ),
        (ProtocolError::Malformed("why"), "malformed message: why"),
        (
            ProtocolError::UnsupportedVersion(9),
            "unsupported protocol version 9",
        ),
    ] {
        assert_eq!(error.to_string(), shown);
    }
}
