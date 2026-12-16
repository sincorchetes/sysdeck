//! The graphics card the user chose for an application, kept in `config.toml`.
//!
//! An application is named by its desktop entry (`desktop:firefox.desktop`) or, for a favorite
//! of the user's own, by its name (`favorite:Blender`); the card by its place on the PCI bus.
//! The file is untrusted: what is not a name of those kinds with an address is dropped, and
//! there are never more than [`MAX_ENTRIES`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    favorite_app::{valid_desktop_id, valid_name},
    gpu_select::is_pci_address,
};

/// Most applications with a card chosen.
pub const MAX_ENTRIES: usize = 128;

/// The key of an application that comes with a desktop entry.
pub fn desktop_key(desktop_id: &str) -> String {
    format!("desktop:{desktop_id}")
}

/// The key of a favorite application of the user's own.
pub fn favorite_key(name: &str) -> String {
    format!("favorite:{name}")
}

fn is_key(key: &str) -> bool {
    key.strip_prefix("desktop:").is_some_and(valid_desktop_id)
        || key.strip_prefix("favorite:").is_some_and(valid_name)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AppGpu(BTreeMap<String, String>);

impl AppGpu {
    pub fn is_unset(&self) -> bool {
        self.0.is_empty()
    }

    /// The same, with what cannot be right dropped.
    pub fn sanitized(self) -> Self {
        Self(
            self.0
                .into_iter()
                .filter(|(key, pci)| is_key(key) && is_pci_address(pci))
                .take(MAX_ENTRIES)
                .collect(),
        )
    }

    /// The card chosen for the application, by its address.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    /// Chooses `pci` for the application, or forgets the choice with `None`. What is not a
    /// key or an address, or would make more than [`MAX_ENTRIES`], changes nothing.
    pub fn set(&mut self, key: &str, pci: Option<&str>) {
        match pci {
            None => {
                self.0.remove(key);
            }
            Some(pci) if is_key(key) && is_pci_address(pci) => {
                if self.0.contains_key(key) || self.0.len() < MAX_ENTRIES {
                    self.0.insert(key.to_owned(), pci.to_owned());
                }
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;
