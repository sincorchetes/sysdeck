//! What the library says is never kept: it carries paths and free text from the repository.

use crate::error::RepoError;
use rustic_core::RusticError;

/// A failure of the library inside a repository that is there: a wrong password is told
/// apart, anything else is the repository (or the disk under it) not being as it should.
// The library's `Result` carries a box, and these are passed to `map_err` as they are.
#[allow(clippy::boxed_local)]
pub(super) fn repository(err: Box<RusticError>) -> RepoError {
    if err.is_incorrect_password() {
        RepoError::WrongPassword
    } else {
        RepoError::Corrupt
    }
}

/// A failure of the library while it makes or reaches something (the backends, a backup).
#[allow(clippy::boxed_local)]
pub(super) fn reaching(err: Box<RusticError>) -> RepoError {
    if err.is_incorrect_password() {
        RepoError::WrongPassword
    } else {
        RepoError::Io
    }
}

pub(super) fn io(_: std::io::Error) -> RepoError {
    RepoError::Io
}
