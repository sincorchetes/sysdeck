use sysdeck_ipp::{HttpError, SafeText, WireError};

use super::*;

fn ipp(status: Status) -> Error {
    Error::Ipp {
        status,
        message: SafeText::default(),
    }
}

#[test]
fn only_not_found_and_an_answer_without_a_printer_mean_no_default() {
    assert!(no_default(&ipp(Status::NOT_FOUND)));
    assert!(no_default(&Error::Malformed("printer")));
    for real in [
        Error::NotRunning,
        Error::Timeout,
        Error::Io(std::io::ErrorKind::BrokenPipe),
        Error::UntrustedPeer,
        Error::Wire(WireError::Truncated),
        Error::Http(HttpError::Status(500)),
        Error::Invalid("x"),
        ipp(Status::FORBIDDEN),
        ipp(Status(0x0404)),
    ] {
        assert!(!no_default(&real), "{real:?}");
    }
}

#[test]
fn a_missing_or_silent_cupsd_is_not_running() {
    assert_eq!(Failure::from(Error::NotRunning), Failure::NotRunning);
    assert_eq!(Failure::from(Error::Timeout), Failure::NotRunning);
}

#[test]
fn the_answers_that_ask_for_an_administrator_need_authorization() {
    for status in [
        Status::FORBIDDEN,
        Status::NOT_AUTHENTICATED,
        Status::NOT_AUTHORIZED,
    ] {
        assert_eq!(Failure::from(ipp(status)), Failure::NeedsAuthorization);
    }
    assert_eq!(
        Failure::from(Error::Http(HttpError::Status(403))),
        Failure::NeedsAuthorization
    );
}

#[test]
fn not_found_is_gone_and_the_rest_is_other() {
    assert_eq!(Failure::from(ipp(Status::NOT_FOUND)), Failure::Gone);
    assert_eq!(Failure::from(ipp(Status(0x0404))), Failure::Other);
    assert_eq!(
        Failure::from(Error::Wire(WireError::Truncated)),
        Failure::Other
    );
    assert_eq!(Failure::from(Error::Malformed("job")), Failure::Other);
    assert_eq!(Failure::from(Error::UntrustedPeer), Failure::Other);
}
