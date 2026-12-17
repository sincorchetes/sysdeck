//! What the keyring lists, and which of it a few typed words find. Nothing here talks to the bus.

use sysdeck_core::keyring::Row;

/// Most characters of what is typed to search for.
pub const MOST_TYPED: usize = 64;
/// Most entries kept: the keyring holds far fewer, and a vault is not a place for a flood.
pub const MOST_ENTRIES: usize = 20_000;

/// An entry as the box knows it: enough to find it and to ask for its secret. Never a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub user: String,
    pub url: String,
    /// A one-time code: what is copied is the code of now, not a secret that is kept.
    pub one_time: bool,
}

impl Entry {
    /// The entry of a row of `List`, or `None` for what is not for a person to look up: the
    /// passwords of networks belong to NetworkManager.
    pub fn of(row: Row) -> Option<Self> {
        let (id, kind, name, attributes) = row;
        if kind == "network" {
            return None;
        }
        let attribute = |key: &str| attributes.get(key).cloned().unwrap_or_default();
        Some(Self {
            id,
            name,
            user: attribute("user"),
            url: attribute("url"),
            one_time: kind == "totp",
        })
    }

    fn contains(&self, term: &str) -> bool {
        [&self.name, &self.user, &self.url]
            .iter()
            .any(|field| field.to_lowercase().contains(term))
    }
}

/// The entries that every typed word is found in (in the name, the user or the address, whatever
/// the case), in the order of their names; those that begin with the first word come first.
/// Gives the places in `entries`.
pub fn find(entries: &[Entry], typed: &str) -> Vec<usize> {
    let terms: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    let mut found: Vec<usize> = (0..entries.len())
        .filter(|&at| terms.iter().all(|term| entries[at].contains(term)))
        .collect();
    let begins = |at: usize| {
        terms
            .first()
            .is_some_and(|term| entries[at].name.to_lowercase().starts_with(term))
    };
    found.sort_by_key(|&at| (!begins(at), entries[at].name.to_lowercase()));
    found
}

#[cfg(test)]
mod tests;
