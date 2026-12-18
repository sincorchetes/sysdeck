use std::io::ErrorKind;

use super::*;

#[test]
fn wire_errors_say_what_is_wrong() {
    let cases = [
        (WireError::Truncated, "the message ends too soon"),
        (WireError::TooLarge("groups"), "groups is over its limit"),
        (WireError::BadVersion(3, 1), "IPP version 3.1 is not spoken"),
        (WireError::BadTag(0x99), "unexpected tag 0x99"),
        (
            WireError::BadLength("integer"),
            "integer has a wrong length",
        ),
        (WireError::BadText("name"), "name is not valid text"),
        (WireError::Misplaced("value"), "value is out of place"),
        (WireError::Nesting, "collections nest too deep"),
        (WireError::Empty("member"), "member has no value"),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn http_errors_say_what_is_wrong() {
    assert_eq!(HttpError::Status(401).to_string(), "HTTP status 401");
    for error in [
        HttpError::BadChunk,
        HttpError::NotIpp,
        HttpError::BodyTooLarge,
    ] {
        assert_eq!(
            error.to_string(),
            format!("HTTP exchange failed: {error:?}")
        );
    }
}

#[test]
fn errors_say_what_is_wrong() {
    let ipp = Error::Ipp {
        status: Status::FORBIDDEN,
        message: SafeText::new("no way", 20),
    };
    let cases = [
        (Error::NotRunning, "CUPS is not running"),
        (Error::Timeout, "CUPS did not answer in time"),
        (Error::Io(ErrorKind::BrokenPipe), "I/O error: broken pipe"),
        (Error::Http(HttpError::Status(500)), "HTTP status 500"),
        (Error::Wire(WireError::Nesting), "collections nest too deep"),
        (ipp, "IPP status 0x0401: no way"),
        (Error::Invalid("job id"), "invalid argument: job id"),
        (Error::Malformed("printer"), "the answer lacks printer"),
        (
            Error::UntrustedPeer,
            "the socket is not owned by the expected user",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn io_errors_map_to_what_a_panel_can_say() {
    let map = |kind: ErrorKind| Error::from(io::Error::from(kind));
    assert_eq!(map(ErrorKind::TimedOut), Error::Timeout);
    assert_eq!(map(ErrorKind::WouldBlock), Error::Timeout);
    assert_eq!(map(ErrorKind::NotFound), Error::NotRunning);
    assert_eq!(map(ErrorKind::ConnectionRefused), Error::NotRunning);
    assert_eq!(
        map(ErrorKind::UnexpectedEof),
        Error::Http(HttpError::Truncated)
    );
    assert_eq!(
        map(ErrorKind::PermissionDenied),
        Error::Io(ErrorKind::PermissionDenied)
    );
}

#[test]
fn only_the_authorization_answers_ask_for_authorization() {
    for (status, asks) in [
        (Status::FORBIDDEN, true),
        (Status::NOT_AUTHENTICATED, true),
        (Status::NOT_AUTHORIZED, true),
        (Status::NOT_FOUND, false),
        (Status::OK, false),
    ] {
        let error = Error::Ipp {
            status,
            message: SafeText::default(),
        };
        assert_eq!(error.needs_authorization(), asks, "{status:?}");
    }
    assert!(Error::Http(HttpError::Status(401)).needs_authorization());
    assert!(Error::Http(HttpError::Status(403)).needs_authorization());
    assert!(!Error::Http(HttpError::Status(402)).needs_authorization());
    assert!(!Error::Timeout.needs_authorization());
}

#[test]
fn status_codes_are_classified() {
    assert!(Status::OK.is_success() && Status(0x0001).is_success() && Status(0x00FF).is_success());
    assert!(!Status(0x0100).is_success() && !Status::FORBIDDEN.is_success());
    assert!(!Status(0x0400).needs_authorization() && !Status(0x0404).needs_authorization());
}
