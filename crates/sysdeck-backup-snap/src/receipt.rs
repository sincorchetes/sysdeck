//! What a copy says it made. The copy is another process that reads untrusted files, so what it
//! answers is checked here before anyone relies on it: an id of a snapshot is 64 lowercase hex
//! digits and nothing else.

use std::fmt;

use crate::error::SnapError;

const ID_LEN: usize = 64;

/// The id of the snapshot that a copy wrote to the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt(String);

impl Receipt {
    pub fn new(text: &str) -> Result<Self, SnapError> {
        let shape = text.len() == ID_LEN
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if shape {
            Ok(Self(text.to_owned()))
        } else {
            Err(SnapError::Invalid(
                "a snapshot id is 64 lowercase hex digits",
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Receipt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a copy left behind. `Nothing` is a trial: it made no snapshot, and no run that ended
/// with it may say that it copied.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Copied {
    #[default]
    Nothing,
    Snapshot(Receipt),
}
