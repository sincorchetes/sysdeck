//! The entries of the keyring written as a KDBX 4 file, which KeePass, KeePassXC and the managers
//! that read KDBX open, so that nobody is tied to the keyring (`docs/design/keyring.md`,
//! "Export"). The file is protected with a password the user chooses, with Argon2id and AES-256;
//! it is made in memory that is wiped and **handed back as bytes**: where it is written is the
//! caller's. No D-Bus, no graphics, no files.

mod write;

use std::collections::BTreeMap;

use zeroize::Zeroizing;

pub use write::{Cost, kdbx};

/// What the keyring holds of one entry.
#[derive(Clone, PartialEq, Eq)]
pub struct Record {
    /// `password`, `secret` or `totp` (`network` entries are the agent's, never exported).
    pub kind: String,
    pub name: String,
    /// `user`, `url` and `folder` are the ones that are written; the others are not.
    pub attributes: BTreeMap<String, String>,
    pub secret: Zeroizing<String>,
    pub notes: Zeroizing<String>,
}

impl std::fmt::Debug for Record {
    /// What is kept, never what it holds.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Record")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A password is needed to protect the file.
    NoPassword,
    /// More entries than a vault holds: not something that was made here.
    TooMany(usize),
    /// The file could not be made.
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPassword => f.write_str("a password is needed to protect the file"),
            Self::TooMany(count) => write!(f, "{count} entries are too many"),
            Self::Failed(reason) => write!(f, "the file could not be made: {reason}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests;
