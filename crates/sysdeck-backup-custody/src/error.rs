//! What stopped the tool, as a closed list: never a secret, never what a program printed.

use std::fmt;

use sysdeck_backup_capture::{ToolError, Unready};
use sysdeck_backup_key::{KeyError, SealError};
use sysdeck_backup_repo::RepoError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Something that must not be overwritten is there: the text says what.
    Exists(&'static str),
    /// A file of the configuration is missing or not what it must be.
    Unready(Unready),
    Repository(RepoError),
    Key(KeyError),
    Seal(SealError),
    /// A file could not be written or removed.
    Io(&'static str),
    /// The groups were not typed back, or not right in three tries.
    NotConfirmed,
    /// What came back from the seal is not what went in.
    Mismatch,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exists(what) => write!(f, "{what} is already there: nothing was overwritten"),
            Self::Unready(why) => write!(f, "not ready: {why:?}"),
            Self::Repository(why) => write!(f, "the repository: {why}"),
            Self::Key(why) => write!(f, "the key: {why}"),
            Self::Seal(why) => write!(f, "sealing: {why}"),
            Self::Io(what) => write!(f, "could not write {what}"),
            Self::NotConfirmed => f.write_str("the recovery key was not confirmed"),
            Self::Mismatch => f.write_str("the sealed key is not the key that was sealed"),
        }
    }
}

impl std::error::Error for Error {}

impl From<ToolError> for Error {
    fn from(why: ToolError) -> Self {
        match why {
            ToolError::Unready(why) => Self::Unready(why),
            ToolError::Exists => Self::Exists("a repository or its pin"),
            ToolError::Failed => Self::Io("the repository"),
        }
    }
}

impl From<RepoError> for Error {
    fn from(why: RepoError) -> Self {
        Self::Repository(why)
    }
}

impl From<KeyError> for Error {
    fn from(why: KeyError) -> Self {
        Self::Key(why)
    }
}

impl From<SealError> for Error {
    fn from(why: SealError) -> Self {
        Self::Seal(why)
    }
}
