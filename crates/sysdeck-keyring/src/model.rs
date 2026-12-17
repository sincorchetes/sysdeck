//! What the panel knows of the keyring: whether the vault is there and open, and the entries.
//! Everything read from the bus is bounded and cleaned before it is kept.

use std::collections::{BTreeMap, HashMap};

use sysdeck_core::keyring::Row;

/// Most entries kept: the vault takes no more.
pub const MAX_ITEMS: usize = 4096;
/// Longest name, attribute name and value kept.
pub const MAX_TEXT: usize = 256;
/// Most attributes of an entry kept.
pub const MAX_ATTRIBUTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Vault {
    /// There is no vault yet.
    #[default]
    Missing,
    Locked,
    Unlocked,
}

impl Vault {
    pub fn of(exists: bool, unlocked: bool) -> Self {
        match (exists, unlocked) {
            (false, _) => Self::Missing,
            (true, false) => Self::Locked,
            (true, true) => Self::Unlocked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub attributes: BTreeMap<String, String>,
}

impl Item {
    pub fn attribute(&self, name: &str) -> &str {
        self.attributes.get(name).map_or("", String::as_str)
    }
}

/// What the panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub vault: Vault,
    pub items: Vec<Item>,
    /// The code of each one-time entry now, and the seconds it lasts.
    pub codes: HashMap<String, (String, u32)>,
    /// Whether the vault opens with the password of the login (it has a `login` slot).
    pub login_slot: bool,
}

/// `text` without control characters, cut to `most` characters.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect()
}

impl Snapshot {
    pub fn locked(vault: Vault, login_slot: bool) -> Self {
        Self {
            vault,
            login_slot,
            ..Self::default()
        }
    }

    pub fn from_rows(
        rows: Vec<Row>,
        codes: HashMap<String, (String, u32)>,
        login_slot: bool,
    ) -> Self {
        let items = rows
            .into_iter()
            .take(MAX_ITEMS)
            .map(|(id, kind, name, attributes)| Item {
                id: clean(&id, 32),
                kind: clean(&kind, 16),
                name: clean(&name, MAX_TEXT),
                attributes: attributes
                    .into_iter()
                    .take(MAX_ATTRIBUTES)
                    .map(|(name, value)| (clean(&name, 64), clean(&value, MAX_TEXT)))
                    .collect(),
            })
            .collect();
        Self {
            vault: Vault::Unlocked,
            items,
            codes,
            login_slot,
        }
    }
}

#[cfg(test)]
mod tests;
