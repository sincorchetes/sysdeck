use super::*;
use crate::remote_error::RemoteError;

fn remote(code: i32, message: &str) -> ClientError {
    ClientError::Remote(RemoteError {
        code,
        domain: 0,
        message: message.into(),
    })
}

#[test]
fn the_codes_of_libvirt_decide_and_not_its_words() {
    assert_eq!(map(remote(NO_DOMAIN, "")), HvError::NotFound);
    for code in [
        ACCESS_DENIED,
        AUTH_FAILED,
        AUTH_CANCELLED,
        AUTH_UNAVAILABLE,
        OPERATION_DENIED,
    ] {
        assert_eq!(map(remote(code, "")), HvError::Denied, "{code}");
    }
    assert!(matches!(
        map(remote(NO_SUPPORT, "")),
        HvError::Unsupported(_)
    ));
    // The same words under another code are only a failure.
    assert!(matches!(
        map(remote(1, "Domain not found: access denied")),
        HvError::Failed(_)
    ));
}

#[test]
fn the_text_of_a_failure_is_sanitized() {
    let HvError::Failed(text) = map(remote(1, "boom\u{1b}]52;c;AAAA\u{7}")) else {
        unreachable!("a Failed was expected")
    };
    assert!(text.as_str().starts_with("boom"));
    assert!(!text.as_str().chars().any(char::is_control));
}

#[test]
fn a_socket_that_is_not_there_or_that_does_not_answer() {
    let io = |kind| map(ClientError::Codec(Error::Io(kind)));
    assert_eq!(
        io(ErrorKind::NotFound),
        HvError::Unavailable(Unavailable::NotInstalled)
    );
    assert_eq!(io(ErrorKind::PermissionDenied), HvError::Denied);
    for kind in [ErrorKind::ConnectionRefused, ErrorKind::BrokenPipe] {
        assert_eq!(
            io(kind),
            HvError::Unavailable(Unavailable::NotRunning),
            "{kind:?}"
        );
    }
    assert_eq!(
        map(ClientError::Codec(Error::Closed)),
        HvError::Unavailable(Unavailable::NotRunning)
    );
    assert_eq!(
        map(ClientError::Closed),
        HvError::Unavailable(Unavailable::NotRunning)
    );
}

#[test]
fn a_list_is_too_many_and_a_text_is_too_large() {
    let long = |what, max| {
        map(ClientError::Codec(Error::TooLong {
            what,
            len: max + 1,
            max,
        }))
    };
    assert_eq!(
        long("domains", 500),
        HvError::TooMany {
            what: "domains",
            limit: 500
        }
    );
    assert_eq!(
        long("parameters", 4096),
        HvError::TooMany {
            what: "parameters",
            limit: 4096
        }
    );
    assert_eq!(
        long("the XML of a domain", 9),
        HvError::TooLarge {
            what: "the XML of a domain",
            limit: 9
        }
    );
}

#[test]
fn what_the_daemon_should_not_say_is_malformed_and_the_rest_is_refused() {
    for error in [
        ClientError::Codec(Error::Truncated),
        ClientError::Codec(Error::BadUtf8),
        ClientError::Unexpected("an event"),
    ] {
        assert!(matches!(map(error), HvError::Malformed(_)));
    }
    assert!(matches!(
        map(ClientError::UnsupportedAuth(vec![1])),
        HvError::Unsupported(_)
    ));
    assert!(matches!(
        map(ClientError::WrongPeer {
            expected: 0,
            found: 1
        }),
        HvError::Failed(_)
    ));
}

#[test]
fn a_daemon_that_is_there_and_does_not_answer_in_time_is_timed_out_and_not_gone() {
    let timed_out = map(ClientError::Codec(Error::Io(ErrorKind::TimedOut)));
    assert_eq!(timed_out, HvError::TimedOut);
}

#[test]
fn what_a_guest_freeze_says_is_told_by_its_code_and_only_for_it() {
    for (code, wanted) in [
        (OPERATION_INVALID, HvError::Guest(GuestFault::NotRunning)),
        (
            AGENT_UNRESPONSIVE,
            HvError::Guest(GuestFault::AgentUnavailable),
        ),
        (
            ARGUMENT_UNSUPPORTED,
            HvError::Guest(GuestFault::AgentUnavailable),
        ),
        (AGENT_COMMAND_TIMEOUT, HvError::TimedOut),
        (OPERATION_TIMEOUT, HvError::TimedOut),
        (NO_DOMAIN, HvError::NotFound),
        (ACCESS_DENIED, HvError::Denied),
    ] {
        assert_eq!(map_guest(remote(code, "x")), wanted, "{code}");
    }
    // The same codes of any other call are only what they were: a failure.
    for code in [OPERATION_INVALID, AGENT_UNRESPONSIVE, ARGUMENT_UNSUPPORTED] {
        assert!(
            matches!(map(remote(code, "x")), HvError::Failed(_)),
            "{code}"
        );
    }
    assert!(matches!(
        map_guest(remote(1, "the agent said no")),
        HvError::Failed(_)
    ));
}

#[test]
fn a_guest_error_that_is_not_the_daemon_is_what_it_always_was() {
    assert_eq!(
        map_guest(ClientError::Closed),
        HvError::Unavailable(Unavailable::NotRunning)
    );
}
