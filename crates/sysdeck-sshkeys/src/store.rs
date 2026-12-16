//! The keys on the disk: `~/.ssh`, read and written as the user of the TUI, with `std::fs`
//! and `ssh-key` (pure Rust, no `ssh-keygen`, no process). It is the same exception as the
//! Files panel: the user's own files, with the user's own rights, nothing privileged.
//!
//! Everything read is bounded (entries, file sizes, keys), a file that is not a regular file
//! is never followed, what is written never replaces something that is there (a key is made
//! with `create_new`), and what is changed or deleted is checked first against the
//! fingerprint the user saw.

use std::path::{Path, PathBuf};

mod read;
mod write;

pub use read::list;
pub use write::{
    Kind, Spec, change_passphrase, delete, generate, private_key, public_key, set_comment,
};

/// Why something was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// There is no such key.
    Missing,
    /// The name is not one a key file can have.
    BadName,
    /// A file with that name is already there.
    Exists,
    /// The key is not the one the user saw: it was changed or replaced since.
    Changed,
    /// The key asks for a passphrase and it was not given, or it is wrong.
    Passphrase,
    /// There is no private key to do this with.
    NoPrivate,
    /// The system's own words for what failed.
    Other(String),
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::Missing,
            std::io::ErrorKind::AlreadyExists => Self::Exists,
            _ => Self::Other(crate::model::clean(&error.to_string(), 200)),
        }
    }
}

impl From<ssh_key::Error> for Error {
    fn from(error: ssh_key::Error) -> Self {
        Self::Other(crate::model::clean(&error.to_string(), 200))
    }
}

/// The path of a file of a key. The name has been checked: letters, digits, `.`, `-` and `_`.
pub(crate) fn path_of(folder: &Path, name: &str, public: bool) -> PathBuf {
    folder.join(if public {
        format!("{name}.pub")
    } else {
        name.to_owned()
    })
}

/// Whether `name` can be the name of a key file: 1 to `MAX_NAME` letters, digits, `.`, `-`
/// and `_`, not starting with a dot and not ending in `.pub`.
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= crate::model::MAX_NAME
        && !name.starts_with('.')
        && !name.ends_with(".pub")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[cfg(test)]
mod limits_tests;
#[cfg(test)]
pub(crate) mod tests;
