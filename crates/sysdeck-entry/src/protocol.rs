//! The protocol between the greeter and the login manager: binary, bounded and strict.
//!
//! A message is a length of four bytes (big-endian), a type byte and fixed fields: a number of
//! two bytes, a flag of one byte (0 or 1), a text (two bytes of length, then UTF-8 with no
//! control characters) or a secret (two bytes of length, then bytes). Anything else is an error,
//! and **after any error the connection is closed**: nothing is skipped over to find the next
//! message.
//!
//! It is not JSON on purpose. A JSON parser copies every string it reads, an answer included,
//! into memory it owns and that cannot be wiped; here an answer is read straight into a
//! [`Secret`](sysdeck_pam::Secret). For the same reason the reader and the writer must not
//! buffer: a `BufReader` would keep a copy of the answer.
//!
//! What the greeter sends is read as untrusted (it may be compromised), and so is what the
//! manager sends (a bug there must not become a crash here).

mod event;
mod request;
mod wire;

use std::{fmt, io};

pub use event::{Event, Reason, SessionInfo};
pub use request::Request;

/// The version of the protocol, in the first message each side sends.
pub const VERSION: u16 = 1;
/// The longest message, in bytes.
pub const MAX_FRAME: usize = 64 * 1024;
/// The longest user name, in bytes.
pub const MAX_USER: usize = 256;
/// The longest text of a prompt, a notice or a failure, in bytes.
pub const MAX_TEXT: usize = 256;
/// The longest id of a session, in bytes.
pub const MAX_ID: usize = 64;
/// The longest name of a session, in bytes.
pub const MAX_NAME: usize = 256;
/// The most sessions in a list.
pub const MAX_SESSIONS: usize = 64;

#[derive(Debug)]
pub enum ProtocolError {
    /// The stream failed or ended, in the middle of a message or not.
    Io(io::Error),
    /// A message longer than [`MAX_FRAME`], refused before reading it.
    Oversized,
    /// A message that is not understood, and why.
    Malformed(&'static str),
    /// The other side speaks a version this one does not.
    UnsupportedVersion(u16),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Oversized => write!(f, "a message is longer than {MAX_FRAME} bytes"),
            Self::Malformed(why) => write!(f, "malformed message: {why}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported protocol version {version}")
            }
        }
    }
}

impl std::error::Error for ProtocolError {}

impl From<io::Error> for ProtocolError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Whether the other side's version is the one spoken here.
pub fn expect_version(theirs: u16) -> Result<(), ProtocolError> {
    if theirs == VERSION {
        Ok(())
    } else {
        Err(ProtocolError::UnsupportedVersion(theirs))
    }
}

/// Whether `id` can name a session: 1 to [`MAX_ID`] ASCII letters, digits, `.`, `_` or `-`.
/// It ends up in the environment of the session and in a message, so nothing else is let in.
pub fn valid_session_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

#[cfg(test)]
mod reason_tests;
#[cfg(test)]
mod tests;
