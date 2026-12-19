use std::io;

use sysdeck_libvirt_rpc::Error;

#[test]
fn every_error_says_what_happened() {
    let cases = [
        (Error::Truncated, "the data ends too soon"),
        (Error::Closed, "the peer closed the connection"),
        (Error::UnknownType(9), "parameter type 9 is unknown"),
        (
            Error::TooLong {
                what: "name",
                len: 9,
                max: 4,
            },
            "name of 9 is above 4",
        ),
        (Error::BadBool(2), "2 is not a boolean"),
        (Error::BadPadding, "the padding is not zero"),
        (Error::BadUtf8, "a string is not UTF-8"),
        (Error::EmbeddedNul, "a string holds a NUL"),
        (Error::TrailingBytes(3), "3 bytes follow the value"),
        (
            Error::PacketTooShort(7),
            "a packet of 7 bytes has no header",
        ),
        (Error::PacketTooLarge(9), "a packet of 9 bytes is too large"),
        (Error::UnknownKind(8), "packet type 8 is unknown"),
        (Error::UnknownStatus(6), "packet status 6 is unknown"),
        (Error::FileDescriptors, "file descriptors are not supported"),
        (
            Error::Io(io::ErrorKind::BrokenPipe),
            "the socket failed: broken pipe",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn an_end_of_file_is_a_truncated_value_and_other_failures_keep_their_kind() {
    assert_eq!(
        Error::from(io::Error::from(io::ErrorKind::UnexpectedEof)),
        Error::Truncated
    );
    assert_eq!(
        Error::from(io::Error::from(io::ErrorKind::TimedOut)),
        Error::Io(io::ErrorKind::TimedOut)
    );
}

#[test]
fn every_client_error_says_what_happened() {
    use sysdeck_libvirt_rpc::{ClientError, RemoteError};
    let cases = [
        (
            ClientError::Codec(Error::Truncated),
            "the data ends too soon",
        ),
        (
            ClientError::Remote(RemoteError {
                code: 1,
                domain: 2,
                message: "no access".into(),
            }),
            "libvirt says: no access",
        ),
        (
            ClientError::Unexpected("an event"),
            "unexpected packet: an event",
        ),
        (
            ClientError::UnsupportedAuth(vec![1]),
            "authentication [1] is not supported",
        ),
        (
            ClientError::WrongPeer {
                expected: 0,
                found: 7,
            },
            "the socket belongs to user 7, not 0",
        ),
        (
            ClientError::Closed,
            "the connection was broken by an earlier call",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
}
