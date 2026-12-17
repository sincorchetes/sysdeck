//! A vault in memory: the master key, its slots and its entries, and the bytes of the file they
//! make. Times and the places of the file are the caller's; nothing here reads a clock or a disk.

use zeroize::Zeroizing;

use crate::{
    crypto::{self, Key, NONCE_LEN, Params},
    entry::{Entry, Invalid},
    limits::*,
    slot::{self, Slot},
};

mod format;

pub use slot::Kind as SlotKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Crypto(crypto::Error),
    /// The bytes are not a vault of this version, or not whole.
    Format,
    /// No slot opens with this password.
    Password,
    /// An entry that is not within the limits.
    Invalid(Invalid),
    /// There is no room for another entry or slot.
    Full,
    /// There is no such entry.
    Missing,
    /// The last slot cannot be removed: nothing would open the vault.
    LastSlot,
}

impl From<crypto::Error> for Error {
    fn from(error: crypto::Error) -> Self {
        Self::Crypto(error)
    }
}

impl From<Invalid> for Error {
    fn from(invalid: Invalid) -> Self {
        Self::Invalid(invalid)
    }
}

#[derive(Clone)]
pub struct Vault {
    master: Key,
    slots: Vec<Slot>,
    entries: Vec<Entry>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault")
            .field("slots", &self.slots.len())
            .field("entries", &self.entries.len())
            .finish()
    }
}

impl Vault {
    /// An empty vault with a new master key, opened by `password` through a slot of `kind`.
    pub fn create(kind: SlotKind, password: &[u8], params: Params) -> Result<Self, Error> {
        let master = Zeroizing::new(crypto::random::<{ crypto::KEY_LEN }>()?);
        let slot = Slot::create(kind, password, &master, params)?;
        Ok(Self {
            master,
            slots: vec![slot],
            entries: Vec::new(),
        })
    }

    /// The vault in `bytes`, and the kind of the slot that `password` opened.
    pub fn open(bytes: &[u8], password: &[u8]) -> Result<(Self, SlotKind), Error> {
        let parts = format::split(bytes)?;
        let (master, kind) = parts
            .slots
            .iter()
            .find_map(|slot| slot.open(password).ok().map(|key| (key, slot.kind)))
            .ok_or(Error::Password)?;
        let plain = crypto::open(&master, &parts.nonce, parts.header, parts.sealed)?;
        let entries = format::entries(&plain)?;
        Ok((
            Self {
                master,
                slots: parts.slots,
                entries,
            },
            kind,
        ))
    }

    /// The bytes of the file, with a new nonce each time.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let nonce = crypto::random::<NONCE_LEN>()?;
        format::join(&self.master, &self.slots, &self.entries, &nonce)
    }

    pub fn slot_kinds(&self) -> Vec<SlotKind> {
        self.slots.iter().map(|slot| slot.kind).collect()
    }

    /// The kinds of the slots of the file in `bytes`, read from its header: nothing is derived
    /// and no password is needed, since the kind of a slot is not a secret.
    pub fn slots_of(bytes: &[u8]) -> Result<Vec<SlotKind>, Error> {
        Ok(format::split(bytes)?
            .slots
            .iter()
            .map(|slot| slot.kind)
            .collect())
    }

    /// Makes the slot of `kind` open with `password`, replacing the one of that kind if there is.
    pub fn set_slot(
        &mut self,
        kind: SlotKind,
        password: &[u8],
        params: Params,
    ) -> Result<(), Error> {
        let slot = Slot::create(kind, password, &self.master, params)?;
        match self.slots.iter().position(|held| held.kind == kind) {
            Some(at) => self.slots[at] = slot,
            None => self.slots.push(slot),
        }
        Ok(())
    }

    pub fn remove_slot(&mut self, kind: SlotKind) -> Result<(), Error> {
        let at = self
            .slots
            .iter()
            .position(|held| held.kind == kind)
            .ok_or(Error::Missing)?;
        if self.slots.len() == 1 {
            return Err(Error::LastSlot);
        }
        self.slots.remove(at);
        Ok(())
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Adds `entry` with a new id and `now` as its times; gives the id.
    pub fn add(&mut self, mut entry: Entry, now: u64) -> Result<String, Error> {
        if self.entries.len() >= MAX_ENTRIES {
            return Err(Error::Full);
        }
        entry.check_content()?;
        entry.id = hex(&crypto::random::<16>()?);
        entry.created = now;
        entry.changed = now;
        let id = entry.id.clone();
        self.entries.push(entry);
        Ok(id)
    }

    /// Replaces the entry that has the id of `entry`, keeping when it was made.
    pub fn update(&mut self, mut entry: Entry, now: u64) -> Result<(), Error> {
        entry.check_content()?;
        let held = self
            .entries
            .iter_mut()
            .find(|held| held.id == entry.id)
            .ok_or(Error::Missing)?;
        entry.created = held.created;
        entry.changed = now;
        *held = entry;
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), Error> {
        let at = self
            .entries
            .iter()
            .position(|entry| entry.id == id)
            .ok_or(Error::Missing)?;
        self.entries.remove(at);
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

#[cfg(test)]
mod limit_tests;
#[cfg(test)]
mod tests;
