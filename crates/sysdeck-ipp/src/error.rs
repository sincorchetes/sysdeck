//! What can go wrong, from the bytes up to the answer of cupsd.

use std::{fmt, io};

use crate::{codes::Status, sanitize::SafeText};

/// A malformed or oversized IPP message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    Truncated,
    TooLarge(&'static str),
    BadVersion(u8, u8),
    BadTag(u8),
    BadLength(&'static str),
    BadText(&'static str),
    Misplaced(&'static str),
    Nesting,
    Empty(&'static str),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("the message ends too soon"),
            Self::TooLarge(what) => write!(f, "{what} is over its limit"),
            Self::BadVersion(major, minor) => {
                write!(f, "IPP version {major}.{minor} is not spoken")
            }
            Self::BadTag(tag) => write!(f, "unexpected tag 0x{tag:02x}"),
            Self::BadLength(what) => write!(f, "{what} has a wrong length"),
            Self::BadText(what) => write!(f, "{what} is not valid text"),
            Self::Misplaced(what) => write!(f, "{what} is out of place"),
            Self::Nesting => f.write_str("collections nest too deep"),
            Self::Empty(what) => write!(f, "{what} has no value"),
        }
    }
}

/// A broken HTTP exchange with cupsd.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    BadStatusLine,
    /// The HTTP status was not 200 (no redirect is ever followed).
    Status(u16),
    HeadersTooLarge,
    BadHeader,
    BadContentLength,
    BadChunk,
    BodyTooLarge,
    Truncated,
    UnsupportedEncoding,
    NotIpp,
    BadResource,
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(code) => write!(f, "HTTP status {code}"),
            other => write!(f, "HTTP exchange failed: {other:?}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The socket is missing or refuses connections: CUPS is not running or not installed.
    NotRunning,
    /// The deadline of the exchange passed.
    Timeout,
    Io(io::ErrorKind),
    Http(HttpError),
    Wire(WireError),
    /// cupsd answered with an IPP error status.
    Ipp {
        status: Status,
        message: SafeText,
    },
    /// An argument that cannot be sent.
    Invalid(&'static str),
    /// The answer is valid IPP but lacks what was asked for.
    Malformed(&'static str),
    /// The socket is not owned by the user the client expects.
    UntrustedPeer,
}

impl Error {
    /// Whether the user may be asked to authorize instead of retrying.
    pub fn needs_authorization(&self) -> bool {
        matches!(self, Self::Ipp { status, .. } if status.needs_authorization())
            || matches!(self, Self::Http(HttpError::Status(401 | 403)))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRunning => f.write_str("CUPS is not running"),
            Self::Timeout => f.write_str("CUPS did not answer in time"),
            Self::Io(kind) => write!(f, "I/O error: {kind}"),
            Self::Http(error) => error.fmt(f),
            Self::Wire(error) => error.fmt(f),
            Self::Ipp { status, message } => write!(f, "IPP status 0x{:04x}: {message}", status.0),
            Self::Invalid(what) => write!(f, "invalid argument: {what}"),
            Self::Malformed(what) => write!(f, "the answer lacks {what}"),
            Self::UntrustedPeer => f.write_str("the socket is not owned by the expected user"),
        }
    }
}

impl std::error::Error for Error {}
impl std::error::Error for WireError {}

impl From<WireError> for Error {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

impl From<HttpError> for Error {
    fn from(error: HttpError) -> Self {
        Self::Http(error)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Self::Timeout,
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => Self::NotRunning,
            io::ErrorKind::UnexpectedEof => Self::Http(HttpError::Truncated),
            kind => Self::Io(kind),
        }
    }
}

#[cfg(test)]
mod tests;
