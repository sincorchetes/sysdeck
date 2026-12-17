//! Many entries at once, for an import: what the panel writes into one pipe and the service reads
//! (`AddMany`). A message would hand every password to the bus daemon, and a pipe of a secret is
//! at most 64 KiB, so this is a pipe of its own, as big as a vault.
//!
//! The service checks every item again as it would one that came by `Add`, so nothing here is
//! trusted: it is only the shape.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// Most items in a batch: what a vault holds.
pub const MAX_ITEMS: usize = 4096;
/// Most bytes of a batch: more than a vault file (16 MiB) can hold once it is encrypted.
pub const MAX_BATCH: usize = 20 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// `password`, `secret` or `totp`.
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub attributes: BTreeMap<String, String>,
    pub secret: Zeroizing<String>,
    #[serde(default)]
    pub notes: Zeroizing<String>,
    /// The id of an entry that this one takes the place of; none for a new one.
    #[serde(default)]
    pub replaces: Option<String>,
}

impl std::fmt::Debug for Item {
    /// What is kept, never what it holds.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Item")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("replaces", &self.replaces)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// More than a batch may hold.
    TooMany,
    /// Not what a batch is.
    Malformed,
}

/// The bytes of a batch, in memory that is wiped.
pub fn encode(items: &[Item]) -> Result<Zeroizing<Vec<u8>>, Refused> {
    if items.len() > MAX_ITEMS {
        return Err(Refused::TooMany);
    }
    let bytes = Zeroizing::new(serde_json::to_vec(items).map_err(|_| Refused::Malformed)?);
    if bytes.len() > MAX_BATCH {
        return Err(Refused::TooMany);
    }
    Ok(bytes)
}

/// The items of a batch: at most [`MAX_ITEMS`], and nothing else in the text.
pub fn decode(bytes: &[u8]) -> Result<Vec<Item>, Refused> {
    if bytes.len() > MAX_BATCH {
        return Err(Refused::TooMany);
    }
    let items: Vec<Item> = serde_json::from_slice(bytes).map_err(|_| Refused::Malformed)?;
    if items.len() > MAX_ITEMS {
        return Err(Refused::TooMany);
    }
    Ok(items)
}

#[cfg(test)]
mod tests;
