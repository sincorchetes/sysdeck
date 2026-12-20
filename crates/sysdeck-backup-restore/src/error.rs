//! What can stop a restore: a closed list with no free text and no name from the repository.

use std::fmt;

use sysdeck_backup_repo::RepoError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreError {
    /// What was asked is not in the snapshot.
    NotFound,
    /// The snapshot no longer holds what was confirmed (the id, the size): nothing was written.
    Changed,
    /// More entries than the limit, or a total of links longer than it: nothing was written.
    TooMany,
    /// Deeper than the limit: nothing was written.
    TooDeep,
    /// The folder does not have room for what is to be written: nothing was written.
    NoSpace,
    /// The folder to write into is not empty.
    NotEmpty,
    /// Two entries of one folder have the same name (a repository that was made on purpose).
    Duplicate,
    /// The repository could not be read, or what it holds is damaged.
    Source(RepoError),
    /// The disk reported an error.
    Io,
}

impl From<RepoError> for RestoreError {
    fn from(error: RepoError) -> Self {
        match error {
            RepoError::NotFound => Self::NotFound,
            RepoError::Changed => Self::Changed,
            other => Self::Source(other),
        }
    }
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "what was asked is not in the snapshot",
            Self::Changed => "the snapshot no longer holds what was confirmed",
            Self::TooMany => "more entries than the limit",
            Self::TooDeep => "deeper than the limit",
            Self::NoSpace => "there is no room for it",
            Self::NotEmpty => "the folder to write into is not empty",
            Self::Duplicate => "two entries have the same name",
            Self::Source(_) => "the repository could not be read",
            Self::Io => "the disk reported an error",
        })
    }
}

impl std::error::Error for RestoreError {}
