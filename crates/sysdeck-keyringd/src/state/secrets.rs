//! What the Secret Service sees of the vault: the entries of kind `password` and `secret`, never
//! a `network` entry (the agent's), a one-time entry, or the service's own.

use sysdeck_vault::{Entry, Kind};

use super::{Error, INTERNAL, Item, State};

/// An entry as the Secret Service lists it: what a listing says, and the times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub item: Item,
    pub created: u64,
    pub changed: u64,
}

fn is_shared(entry: &Entry) -> bool {
    matches!(entry.kind, Kind::Password | Kind::Secret) && !entry.attributes.contains_key(INTERNAL)
}

impl Detail {
    fn of(entry: &Entry) -> Self {
        Self {
            item: Item {
                id: entry.id.clone(),
                kind: entry.kind,
                name: entry.name.clone(),
                attributes: entry.attributes.clone(),
            },
            created: entry.created,
            changed: entry.changed,
        }
    }
}

impl State {
    /// Every entry that the Secret Service shows.
    pub fn shared_entries(&self) -> Result<Vec<Detail>, Error> {
        Ok(self
            .peek()?
            .entries()
            .iter()
            .filter(|entry| is_shared(entry))
            .map(Detail::of)
            .collect())
    }

    /// One entry that the Secret Service shows; any other is as good as missing.
    pub fn shared_entry(&self, id: &str) -> Result<Detail, Error> {
        self.peek()?
            .get(id)
            .filter(|entry| is_shared(entry))
            .map(Detail::of)
            .ok_or(Error::Missing)
    }
}

#[cfg(test)]
mod tests;
