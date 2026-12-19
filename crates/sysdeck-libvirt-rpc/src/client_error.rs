use std::fmt;

use crate::{error::Error, remote_error::RemoteError};

/// What a call can come to. Everything but `Remote` leaves the connection unusable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// The bytes of the daemon were not a valid packet or value, or the socket failed or timed
    /// out.
    Codec(Error),
    /// The daemon understood the call and refused or failed it.
    Remote(RemoteError),
    /// A packet that is not the reply to the call: an event, a stream, another serial.
    Unexpected(&'static str),
    /// The daemon asks for an authentication that is not NONE or POLKIT. Carries what it listed.
    UnsupportedAuth(Vec<i32>),
    /// The other end of the socket is not who we expect.
    WrongPeer { expected: u32, found: u32 },
    /// An earlier call broke the connection.
    Closed,
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Codec(error) => write!(f, "{error}"),
            Self::Remote(error) => write!(f, "libvirt says: {}", error.message),
            Self::Unexpected(what) => write!(f, "unexpected packet: {what}"),
            Self::UnsupportedAuth(types) => write!(f, "authentication {types:?} is not supported"),
            Self::WrongPeer { expected, found } => {
                write!(f, "the socket belongs to user {found}, not {expected}")
            }
            Self::Closed => write!(f, "the connection was broken by an earlier call"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<Error> for ClientError {
    fn from(error: Error) -> Self {
        Self::Codec(error)
    }
}

impl From<std::io::Error> for ClientError {
    fn from(error: std::io::Error) -> Self {
        Self::Codec(error.into())
    }
}
