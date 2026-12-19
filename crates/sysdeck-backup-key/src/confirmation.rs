//! The record that the recovery key was confirmed: a line, in a file that root writes, that names
//! **the repository it is about** and when. It holds nothing secret. The programs that open the
//! repository refuse to start unless it is there and it is the repository that is pinned.

use sysdeck_backup_repo::RepoId;

use crate::error::KeyError;

const HEAD: &str = "recovery-key-confirmed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmation {
    pub repository: RepoId,
    /// Unix seconds.
    pub at: u64,
}

impl Confirmation {
    pub fn encode(&self) -> String {
        format!(
            "{HEAD} repository={} at={}\n",
            self.repository.as_str(),
            self.at
        )
    }

    /// Exactly what `encode` makes: one line, one space between the words, nothing after.
    pub fn decode(text: &str) -> Result<Self, KeyError> {
        let bad = KeyError::Invalid("not a record of a confirmed recovery key");
        let line = text
            .strip_suffix('\n')
            .filter(|l| !l.contains('\n'))
            .ok_or(bad)?;
        let mut words = line.split(' ');
        words.next().filter(|w| *w == HEAD).ok_or(bad)?;
        let repository = words
            .next()
            .and_then(|w| w.strip_prefix("repository="))
            .ok_or(bad)?;
        let at = words
            .next()
            .and_then(|w| w.strip_prefix("at="))
            .ok_or(bad)?;
        let plain = !at.is_empty()
            && at.len() <= 20
            && at.bytes().all(|b| b.is_ascii_digit())
            && (at == "0" || !at.starts_with('0'));
        if words.next().is_some() || !plain {
            return Err(bad);
        }
        Ok(Self {
            repository: RepoId::new(repository).map_err(|_| bad)?,
            at: at.parse().map_err(|_| bad)?,
        })
    }

    /// Whether this is the confirmation of the repository that is pinned.
    pub fn is_for(&self, pinned: &RepoId) -> bool {
        &self.repository == pinned
    }
}
