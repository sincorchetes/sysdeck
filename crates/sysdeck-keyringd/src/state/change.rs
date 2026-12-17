//! What changes the vault: each change is made on a copy and written first, and only a copy
//! that reached the disk replaces what is in memory, so a failed write loses nothing.

use std::{collections::BTreeMap, time::Instant};

use sysdeck_vault::{Entry, Kind, SlotKind};
use zeroize::Zeroizing;

use super::{Error, State};

/// What a caller gives for an entry; the id, the kind of an old one and the times are the
/// vault's.
pub struct Fields {
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    pub secret: Zeroizing<String>,
    pub notes: Zeroizing<String>,
}

impl Fields {
    fn entry(self, kind: Kind) -> Entry {
        let mut entry = Entry::new(kind, &self.name, "");
        entry.attributes = self.attributes;
        entry.secret = self.secret;
        entry.notes = self.notes;
        entry
    }
}

/// One entry of a batch: new, or in the place of `replaces`.
pub struct Planned {
    pub replaces: Option<String>,
    pub kind: Kind,
    pub fields: Fields,
}

impl State {
    /// Adds and replaces many entries in one write: all of them, or none if any is refused.
    /// Gives how many were added and how many replaced.
    pub fn add_many(
        &mut self,
        planned: Vec<Planned>,
        unix: u64,
        now: Instant,
    ) -> Result<(usize, usize), Error> {
        let mut next = self.vault(now)?.clone();
        let (mut added, mut replaced) = (0, 0);
        for Planned {
            replaces,
            kind,
            fields,
        } in planned
        {
            if let Some(id) = replaces {
                let kind = next.get(&id).ok_or(Error::Missing)?.kind;
                let mut entry = fields.entry(kind);
                entry.id = id;
                next.update(entry, unix)?;
                replaced += 1;
            } else {
                next.add(fields.entry(kind), unix)?;
                added += 1;
            }
        }
        self.save(next)?;
        Ok((added, replaced))
    }

    /// Adds an entry and gives its id.
    pub fn add(
        &mut self,
        kind: Kind,
        fields: Fields,
        unix: u64,
        now: Instant,
    ) -> Result<String, Error> {
        let mut next = self.vault(now)?.clone();
        let id = next.add(fields.entry(kind), unix)?;
        self.save(next)?;
        Ok(id)
    }

    /// Replaces what the entry `id` holds; its kind stays.
    pub fn change(
        &mut self,
        id: &str,
        fields: Fields,
        unix: u64,
        now: Instant,
    ) -> Result<(), Error> {
        let mut next = self.vault(now)?.clone();
        let kind = next.get(id).ok_or(Error::Missing)?.kind;
        let mut entry = fields.entry(kind);
        entry.id = id.to_owned();
        next.update(entry, unix)?;
        self.save(next)
    }

    pub fn delete(&mut self, id: &str, now: Instant) -> Result<(), Error> {
        let mut next = self.vault(now)?.clone();
        next.remove(id)?;
        self.save(next)
    }

    /// The password of the vault itself is now `password`.
    pub fn set_password(&mut self, password: &[u8], now: Instant) -> Result<(), Error> {
        let params = self.params;
        let mut next = self.vault(now)?.clone();
        next.set_slot(SlotKind::Own, password, params)?;
        self.save(next)
    }
}
