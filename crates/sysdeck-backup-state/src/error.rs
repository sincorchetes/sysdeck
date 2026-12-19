//! What can go wrong, as a closed list with no free text.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateError {
    /// A file is not what it must be; the text says which rule.
    Malformed(&'static str),
    /// The disk would not read or write it.
    Io,
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(rule) => f.write_str(rule),
            Self::Io => f.write_str("the state could not be read or written"),
        }
    }
}

impl std::error::Error for StateError {}
