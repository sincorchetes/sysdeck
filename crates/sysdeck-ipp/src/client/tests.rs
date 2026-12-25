use std::path::Path;

use super::*;

#[test]
fn outgoing_names_have_no_controls_and_fit_in_255_bytes() {
    assert_eq!(outgoing_name("alice"), "alice");
    assert_eq!(outgoing_name("a\nb\0c"), "a\u{FFFD}b\u{FFFD}c");
    for text in [
        "ñ".repeat(500),
        "日".repeat(500),
        "a".repeat(500),
        "\u{1F600}".repeat(300),
    ] {
        let name = outgoing_name(&text);
        assert!(name.len() <= MAX_NAME_BYTES, "{} bytes", name.len());
        assert!(name.len() > 100);
    }
    assert_eq!(outgoing_name(&"a".repeat(255)).len(), 255);
}

#[test]
fn the_client_acts_as_the_name_it_is_given() {
    assert_eq!(Client::at("/x").user(), "anonymous");
    assert_eq!(Client::at("/x").acting_as("bob").user(), "bob");
    assert_eq!(Client::at("/x").acting_as("b\u{1b}b").user(), "b\u{FFFD}b");
}

#[test]
fn the_local_client_checks_the_owner_of_the_socket_and_has_a_name() {
    let client = Client::local();
    assert_eq!(client.owner, Some(ROOT));
    assert_eq!(client.socket, Path::new(CUPS_SOCKET));
    assert!(!client.user().is_empty());
    assert_eq!(client.timeout, DEFAULT_TIMEOUT);
}

#[test]
fn builders_set_what_they_say() {
    let client = Client::at("/some/path")
        .with_timeout(Duration::from_millis(5))
        .requiring_owner(7);
    assert_eq!(client.timeout, Duration::from_millis(5));
    assert_eq!(client.owner, Some(7));
    assert_eq!(client.socket, Path::new("/some/path"));
    assert_eq!(Client::at("/x").owner, None);
}

#[test]
fn a_deadline_that_has_passed_stops_reads_and_writes() {
    let (left, _right) = UnixStream::pair().unwrap();
    let mut timed = Timed {
        stream: &left,
        deadline: Instant::now(),
    };
    let mut buf = [0u8; 4];
    assert_eq!(
        timed.read(&mut buf).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(
        timed.write(b"x").unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert!(timed.flush().is_ok());
}

#[test]
fn a_deadline_that_has_not_passed_lets_bytes_through() {
    let (left, mut right) = UnixStream::pair().unwrap();
    let mut timed = Timed {
        stream: &left,
        deadline: Instant::now() + Duration::from_secs(5),
    };
    timed.write_all(b"ping").unwrap();
    let mut buf = [0u8; 4];
    right.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"ping");
    right.write_all(b"pong").unwrap();
    timed.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"pong");
}

#[test]
fn a_success_status_passes_the_answer_through() {
    let answer = Message {
        version: (1, 1),
        code: 1,
        request_id: 1,
        groups: vec![],
        data: vec![],
    };
    assert_eq!(succeeded(answer.clone()), Ok(answer));
    let failed = Message {
        version: (1, 1),
        code: 0x0100,
        request_id: 1,
        groups: vec![],
        data: vec![],
    };
    assert!(matches!(
        succeeded(failed),
        Err(Error::Ipp {
            status: Status(0x0100),
            ..
        })
    ));
}
