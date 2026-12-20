//! The errors of a repository: a closed list with no free text.
//!
//! What a library or the disk says (paths included) is never kept: it could carry a name from
//! the repository or a secret, and it is untrusted. Each failure becomes one of these.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoError {
    /// An argument failed its check; the text says which rule, never the value.
    InvalidInput(&'static str),
    /// The password does not open any key of the repository.
    WrongPassword,
    /// The folder is not a repository (no config, an unknown format).
    NotARepository,
    /// `init` found a repository already there.
    AlreadyExists,
    /// The snapshot or the path inside it does not exist.
    NotFound,
    /// A bound of `limits` was passed: too many snapshots, entries or bytes.
    TooMany,
    /// The repository is damaged (a file is missing, truncated or does not decrypt).
    Corrupt,
    /// The destination cannot be reached (not mounted, unplugged, no permission).
    Unavailable,
    /// The folder to back up cannot be read by the user that runs: a permission, not a folder
    /// that is not there.
    Denied,
    /// The library lost something while it backed up (a file it could not read, which it skips
    /// and goes on). The snapshot is not to be trusted: `forgotten` says it was removed; if
    /// not, it is still in the repository and `RusticRepository::unforgotten_snapshot` has
    /// its id.
    Incomplete { forgotten: bool },
    /// Another run holds the repository (a retention run, which excludes everything else, or a
    /// backup or a check, which exclude a retention run): try again later.
    Busy,
    /// What was confirmed is not what the snapshot holds now (the file changed, or its size): a
    /// restore stops, and what the person saw is not what would be written.
    Changed,
    /// Another error of the disk.
    Io,
    /// The library failed in a way that has no case of its own.
    Internal,
}

impl fmt::Display for RepoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(rule) => write!(f, "invalid input: {rule}"),
            Self::WrongPassword => f.write_str("the password does not open the repository"),
            Self::NotARepository => f.write_str("not a repository"),
            Self::AlreadyExists => f.write_str("a repository already exists there"),
            Self::NotFound => f.write_str("no such snapshot or path"),
            Self::TooMany => f.write_str("a limit was passed"),
            Self::Corrupt => f.write_str("the repository is damaged"),
            Self::Unavailable => f.write_str("the destination is not available"),
            Self::Denied => f.write_str("the folder cannot be read"),
            Self::Incomplete { forgotten: true } => {
                f.write_str("the backup lost something; its snapshot was forgotten")
            }
            Self::Incomplete { forgotten: false } => {
                f.write_str("the backup lost something; its snapshot is still there")
            }
            Self::Busy => f.write_str("another run holds the repository"),
            Self::Changed => f.write_str("the snapshot no longer holds what was confirmed"),
            Self::Io => f.write_str("the disk reported an error"),
            Self::Internal => f.write_str("internal error"),
        }
    }
}

impl std::error::Error for RepoError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_never_carries_a_value() {
        let text = RepoError::InvalidInput("path has a NUL").to_string();
        assert_eq!(text, "invalid input: path has a NUL");
        assert_eq!(
            RepoError::WrongPassword.to_string(),
            "the password does not open the repository"
        );
        assert_eq!(RepoError::TooMany.to_string(), "a limit was passed");
        assert_eq!(
            RepoError::Busy.to_string(),
            "another run holds the repository"
        );
    }
}
