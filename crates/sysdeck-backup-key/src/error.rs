//! What can go wrong, as closed lists: never what a program printed, never a part of a secret.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    /// A value failed its check; the text says which rule, never the value.
    Invalid(&'static str),
    /// The system gave no random bytes.
    Random,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(rule) => f.write_str(rule),
            Self::Random => f.write_str("the system gave no random bytes"),
        }
    }
}

impl std::error::Error for KeyError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    /// `systemd-creds` is not there or cannot be started.
    Unavailable,
    /// The program refused, or what it gave back is not what was asked.
    Failed,
    /// It did not end in time and was killed.
    TimedOut,
    /// It printed more than a credential can be.
    TooLong,
    /// The file that was to be made is already there: nothing is overwritten.
    Exists,
}

impl fmt::Display for SealError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "systemd-creds is not available",
            Self::Failed => "systemd-creds failed",
            Self::TimedOut => "systemd-creds took too long",
            Self::TooLong => "systemd-creds printed too much",
            Self::Exists => "the credential file is already there",
        })
    }
}

impl std::error::Error for SealError {}
