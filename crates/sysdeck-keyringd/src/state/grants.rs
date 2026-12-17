//! The grants for programs, kept in the vault as one internal entry: only the service that holds
//! the key can write it, which a file beside the vault could not promise.

use std::{collections::BTreeMap, time::Instant};

use sysdeck_vault::{Entry, Kind};
use zeroize::Zeroizing;

use super::{Error, Fields, State};
use crate::grants::Grants;

/// The attribute that marks an entry as the service's own: it is not listed, and it is not an
/// entry that a program sees.
pub const INTERNAL: &str = "sysdeck.internal";
const GRANTS: &str = "grants";
const NAME: &str = "sysdeck grants";

fn is_grants(entry: &Entry) -> bool {
    entry.kind == Kind::Secret
        && entry
            .attributes
            .get(INTERNAL)
            .is_some_and(|held| held == GRANTS)
}

impl State {
    /// What the user said to programs. A list that cannot be read is no list: every program is
    /// asked again, which is the safe mistake.
    pub fn grants(&mut self, now: Instant) -> Result<Grants, Error> {
        let held = self.vault(now)?.entries().iter().find(|e| is_grants(e));
        Ok(held
            .and_then(|entry| Grants::from_text(&entry.secret).ok())
            .unwrap_or_default())
    }

    /// Keeps the list in place of the one that was kept.
    pub fn set_grants(&mut self, grants: &Grants, unix: u64, now: Instant) -> Result<(), Error> {
        let held = self
            .vault(now)?
            .entries()
            .iter()
            .find(|entry| is_grants(entry))
            .map(|entry| entry.id.clone());
        let fields = Fields {
            name: NAME.to_owned(),
            attributes: BTreeMap::from([(INTERNAL.to_owned(), GRANTS.to_owned())]),
            secret: Zeroizing::new(grants.to_text()),
            notes: Zeroizing::default(),
        };
        match held {
            Some(id) => self.change(&id, fields, unix, now),
            None => self.add(Kind::Secret, fields, unix, now).map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests;
