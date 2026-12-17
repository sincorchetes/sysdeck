//! `org.sysdeck.Keyring1` on the session bus. Secrets come in and go out as pipes; what a
//! message carries is names, kinds, attributes and ids.

use std::{collections::HashMap, sync::Arc};

use zbus::{Connection, OwnedFd, interface, message::Header};

use crate::{
    prompt::{self, OnTheBus},
    shared::{Shared, blocking, unix_now},
};

mod support;

pub use crate::failure::Failure;
use support::{fields, give, kind, note, plan, slot_kind, slot_word, text};
pub use sysdeck_core::keyring::{NAME, PATH};

pub struct Service {
    shared: Arc<Shared>,
}

impl Service {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }
}

/// Tells whoever listens that the key was wiped or is back.
pub async fn announce(connection: &Connection, signal: &str) {
    if let Err(error) = connection
        .emit_signal(None::<&str>, PATH, NAME, signal, &())
        .await
    {
        eprintln!("sysdeck-keyringd: {signal} was not announced: {error}");
    }
}

/// What `sysdeck-keyringd lock` does: asks the running service to lock. It carries no secret.
pub async fn ask_to_lock(connection: &Connection) -> zbus::Result<()> {
    connection
        .call_method(Some(NAME), PATH, Some(NAME), "Lock", &())
        .await
        .map(|_| ())
}

type Row = (String, String, String, HashMap<String, String>);

#[interface(name = "org.sysdeck.Keyring1")]
impl Service {
    /// Whether the vault is there, and whether it is unlocked.
    async fn status(&self) -> (bool, bool) {
        self.shared
            .with(|state, _| (state.exists(), state.is_unlocked()))
    }

    async fn create(
        &self,
        password: OwnedFd,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Failure> {
        note(&header, "creates the vault");
        let password = text(password)?;
        blocking(&self.shared, move |state, now| {
            state.create(password.as_bytes(), now)
        })
        .await?;
        self.shared.woke.notify_one();
        announce(connection, "Unlocked").await;
        Ok(())
    }

    async fn unlock(
        &self,
        password: OwnedFd,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Failure> {
        note(&header, "unlocks");
        let password = text(password)?;
        blocking(&self.shared, move |state, now| {
            state.unlock(password.as_bytes(), now)
        })
        .await?;
        self.shared.woke.notify_one();
        announce(connection, "Unlocked").await;
        Ok(())
    }

    /// Makes the vault, with its first way in of this kind (`own`, `login` or `recovery`),
    /// opened by the password in the pipe.
    async fn create_with_slot(
        &self,
        slot: &str,
        password: OwnedFd,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Failure> {
        note(&header, "creates the vault");
        let slot = slot_kind(slot)?;
        let password = text(password)?;
        blocking(&self.shared, move |state, now| {
            state.create_with(slot, password.as_bytes(), now)
        })
        .await?;
        self.shared.woke.notify_one();
        announce(connection, "Unlocked").await;
        Ok(())
    }

    /// Opens the vault with the password of the login, for the helper that the login manager
    /// starts. If the password is wrong and the vault has a `login` slot, it is remembered for
    /// a few minutes, to be written into the slot when the vault is opened some other way.
    async fn unlock_with_login(
        &self,
        password: OwnedFd,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Failure> {
        note(&header, "unlocks with the password of the login");
        let password = text(password)?;
        let was_open = self.shared.with(|state, _| state.is_unlocked());
        blocking(&self.shared, move |state, now| {
            state.unlock_with_login(&password, now)
        })
        .await?;
        if !was_open {
            self.shared.woke.notify_one();
            announce(connection, "Unlocked").await;
        }
        Ok(())
    }

    /// The vault now also opens with the password in the pipe, as the password of the login.
    async fn set_login_slot(
        &self,
        password: OwnedFd,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        note(&header, "makes the password of the login open the vault");
        let password = text(password)?;
        Ok(blocking(&self.shared, move |state, now| {
            state.set_login_slot(password.as_bytes(), now)
        })
        .await?)
    }

    /// The vault no longer opens with the password of the login.
    async fn remove_login_slot(&self, #[zbus(header)] header: Header<'_>) -> Result<(), Failure> {
        note(&header, "stops the password of the login opening the vault");
        Ok(self
            .shared
            .with(|state, now| state.remove_login_slot(now))?)
    }

    /// The ways in that the vault has: `own`, `login`, `recovery`. Nothing is derived.
    async fn slots(&self) -> Result<Vec<String>, Failure> {
        let slots = self.shared.with(|state, _| state.slots())?;
        Ok(slots.into_iter().map(slot_word).collect())
    }

    async fn lock(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) {
        note(&header, "locks");
        if self.shared.lock() {
            announce(connection, "Locked").await;
        }
    }

    /// The password of the vault itself becomes the one in the pipe.
    async fn set_password(
        &self,
        password: OwnedFd,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        note(&header, "changes the password");
        let password = text(password)?;
        Ok(blocking(&self.shared, move |state, now| {
            state.set_password(password.as_bytes(), now)
        })
        .await?)
    }

    /// Opens the vault by asking the user for the password in a window of the session, or makes
    /// it if there is none. For a program that needs it open and has no box of its own. Returns
    /// when it is open, or says why it is not. It may take as long as the user does.
    async fn unlock_with_prompt(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Failure> {
        note(&header, "asks the user to unlock");
        let opened = prompt::unlock(&self.shared, &OnTheBus(connection.clone())).await?;
        if opened {
            self.shared.woke.notify_one();
            announce(connection, "Unlocked").await;
        }
        Ok(())
    }

    /// Id, kind, name and attributes of each entry.
    async fn list(&self) -> Result<Vec<Row>, Failure> {
        let items = self.shared.with(|state, _| state.list())?;
        Ok(items
            .into_iter()
            .map(|item| {
                let attributes = item.attributes.into_iter().collect();
                (item.id, item.kind.name().to_owned(), item.name, attributes)
            })
            .collect())
    }

    async fn add(
        &self,
        kind_word: &str,
        name: &str,
        attributes: HashMap<String, String>,
        secret: OwnedFd,
        notes: OwnedFd,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<String, Failure> {
        note(&header, &format!("adds {name:.40}"));
        let kind = kind(kind_word)?;
        let fields = fields(name, attributes, secret, notes)?;
        Ok(self
            .shared
            .with(|state, now| state.add(kind, fields, unix_now(), now))?)
    }

    async fn change(
        &self,
        id: &str,
        name: &str,
        attributes: HashMap<String, String>,
        secret: OwnedFd,
        notes: OwnedFd,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        note(&header, &format!("changes {name:.40}"));
        let fields = fields(name, attributes, secret, notes)?;
        Ok(self
            .shared
            .with(|state, now| state.change(id, fields, unix_now(), now))?)
    }

    /// Many entries at once, all or none: the pipe holds a batch (`sysdeck_core::keyring::batch`).
    /// Gives how many were added and how many replaced.
    async fn add_many(
        &self,
        batch: OwnedFd,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(u32, u32), Failure> {
        let planned = plan(batch)?;
        note(&header, &format!("imports {} entries", planned.len()));
        let (added, replaced) = self
            .shared
            .with(|state, now| state.add_many(planned, unix_now(), now))?;
        Ok((added as u32, replaced as u32))
    }

    async fn delete(&self, id: &str, #[zbus(header)] header: Header<'_>) -> Result<(), Failure> {
        note(&header, &format!("deletes {id:.32}"));
        Ok(self.shared.with(|state, now| state.delete(id, now))?)
    }

    /// The secret of an entry, in a pipe.
    async fn get_secret(
        &self,
        id: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OwnedFd, Failure> {
        note(&header, &format!("reads the secret of {id:.32}"));
        let secret = self.shared.with(|state, now| state.secret(id, now))?;
        give(&secret)
    }

    async fn get_notes(
        &self,
        id: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OwnedFd, Failure> {
        note(&header, &format!("reads the notes of {id:.32}"));
        let notes = self.shared.with(|state, now| state.notes(id, now))?;
        give(&notes)
    }

    /// The code of a one-time entry now, and the seconds it lasts.
    async fn code(&self, id: &str) -> Result<(String, u32), Failure> {
        let (code, left) = self.shared.with(|state, _| state.code(id, unix_now()))?;
        Ok((code, u32::try_from(left).unwrap_or(u32::MAX)))
    }

    /// Says that someone is using it, so that it does not lock for being unused. `List`, `Code`
    /// and `Status` do not say it: a panel that looks again and again is not a person.
    async fn touch(&self) {
        self.shared.with(|state, now| state.touch(now));
    }

    #[zbus(signal)]
    async fn locked(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn unlocked(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod prompt_tests;

#[cfg(test)]
mod login_tests;

#[cfg(test)]
mod lock_tests;
