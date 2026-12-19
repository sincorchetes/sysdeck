//! The errors of the layer: closed lists with no free text, never the output of a program.

use std::fmt;

/// A value from outside failed its check; the text says which rule, never the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapError {
    Invalid(&'static str),
}

impl fmt::Display for SnapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(rule) => f.write_str(rule),
        }
    }
}

impl std::error::Error for SnapError {}

/// What a step of a runner can say. Whatever a command printed is dropped before it gets here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerError {
    /// The command was refused or ended with an error.
    Failed,
    /// The thing is not there (any more): an unmount of what is not mounted, a snapshot that is
    /// already gone. Cleanup counts it as done.
    Gone,
    /// The thing is in use: a snapshot that is still mounted.
    Busy,
    /// The command did not end in time and was abandoned.
    TimedOut,
}

impl fmt::Display for RunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Failed => "the command failed",
            Self::Gone => "it is not there",
            Self::Busy => "it is in use",
            Self::TimedOut => "the command timed out",
        })
    }
}

impl std::error::Error for RunnerError {}
