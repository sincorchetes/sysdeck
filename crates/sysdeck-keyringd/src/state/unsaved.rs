//! What a save that was refused because the file changed leaves behind, and who may see it.
//!
//! The vault that is served (listed, read, given to a client of Secret Service) is always what
//! the file had when it was read or last written. What the user tried to save after another
//! program wrote the file is kept apart, in memory that is wiped when the vault is locked, and
//! only the export of the panel can read it, through the methods of this file: it was never
//! written, so no other program has any business with it.

use std::time::Instant;

use sysdeck_vault::Vault;
use zeroize::Zeroizing;

use super::{Error, INTERNAL, Item, Open, State};

impl Open {
    /// The vault that a change is made on: the copy that was refused, if there is one, so that
    /// it has every change since the file was written by someone else; the served vault if not.
    pub(super) fn working_copy(&self) -> Vault {
        self.unsaved.as_ref().unwrap_or(&self.vault).clone()
    }
}

/// What a listing says of the entries of a vault: never the secret, never the notes, and not
/// what the service keeps for itself.
pub(super) fn items_of(vault: &Vault) -> Vec<Item> {
    vault
        .entries()
        .iter()
        .filter(|entry| !entry.attributes.contains_key(INTERNAL))
        .map(|entry| Item {
            id: entry.id.clone(),
            kind: entry.kind,
            name: entry.name.clone(),
            attributes: entry.attributes.clone(),
        })
        .collect()
}

impl State {
    /// The vault to make a change on, and the keyring counts as used.
    pub(super) fn editable(&mut self, now: Instant) -> Result<Vault, Error> {
        let open = self.open.as_mut().ok_or(Error::Locked)?;
        open.touched = now;
        Ok(open.working_copy())
    }

    /// Whether there is something that was refused and kept apart.
    pub fn has_unsaved(&self) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.unsaved.is_some())
    }

    fn unsaved(&self) -> Result<&Vault, Error> {
        let open = self.open.as_ref().ok_or(Error::Locked)?;
        open.unsaved.as_ref().ok_or(Error::Missing)
    }

    /// The entries of what was refused. `Missing` if nothing was.
    pub fn list_unsaved(&self) -> Result<Vec<Item>, Error> {
        Ok(items_of(self.unsaved()?))
    }

    pub fn secret_unsaved(&mut self, id: &str, now: Instant) -> Result<Zeroizing<String>, Error> {
        let secret = self
            .unsaved()?
            .get(id)
            .ok_or(Error::Missing)?
            .secret
            .clone();
        self.touch(now);
        Ok(secret)
    }

    pub fn notes_unsaved(&mut self, id: &str, now: Instant) -> Result<Zeroizing<String>, Error> {
        let notes = self.unsaved()?.get(id).ok_or(Error::Missing)?.notes.clone();
        self.touch(now);
        Ok(notes)
    }
}
