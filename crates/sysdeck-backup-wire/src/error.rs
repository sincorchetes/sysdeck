//! Why a line was not accepted: a closed list, with no part of the text in it.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// A field is missing, repeated, out of order, empty, or its value is not what it must be.
    Malformed(&'static str),
    TooLong,
    /// More than one line, or no end of line, or bytes after the end.
    Trailing,
    /// A verb that this class does not serve.
    NotForThisClass,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(rule) => f.write_str(rule),
            Self::TooLong => f.write_str("too long"),
            Self::Trailing => f.write_str("not exactly one line"),
            Self::NotForThisClass => f.write_str("not a request of this class"),
        }
    }
}

impl std::error::Error for WireError {}
