//! Opening the vault with the password of the login: the `login` slot, and what happens when
//! that password changed (`docs/design/keyring.md`, "Stage 6").

use std::time::{Duration, Instant};

use sysdeck_vault::{SlotKind, Vault};
use zeroize::Zeroizing;

use super::{Error, State, store};

/// How long a login password that did not open the vault is remembered, in memory only, to be
/// written into the `login` slot the next time the vault is opened.
pub const REMEMBERED_FOR: Duration = Duration::from_secs(10 * 60);

/// A login password that did not open the vault, and when it came.
pub(super) struct Remembered {
    password: Zeroizing<String>,
    since: Instant,
}

impl State {
    /// The kinds of the slots of the vault, read from its file: no password is needed. Empty if
    /// there is no vault.
    pub fn slots(&self) -> Result<Vec<SlotKind>, Error> {
        match store::read(&self.file)? {
            Some(bytes) => Ok(Vault::slots_of(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    fn has_login_slot(&self) -> bool {
        self.slots()
            .is_ok_and(|slots| slots.contains(&SlotKind::Login))
    }

    /// Opens the vault with the password of the login. If it does not open it **and the vault
    /// has a `login` slot** (the user made one), the password is remembered, so that the next
    /// time the vault is opened the slot is rewritten with it. If it is open already nothing is
    /// done, and a vault with no `login` slot never remembers anything.
    pub fn unlock_with_login(&mut self, password: &str, now: Instant) -> Result<(), Error> {
        if self.open.is_some() {
            return Ok(());
        }
        match self.unlock(password.as_bytes(), now) {
            Err(Error::Password) if self.has_login_slot() => {
                self.login = Some(Remembered {
                    password: Zeroizing::new(password.to_owned()),
                    since: now,
                });
                Err(Error::Password)
            }
            other => other,
        }
    }

    /// Whether a password of the login was remembered that has not been written yet: the user
    /// is told it changed and asked for the previous one.
    pub fn login_changed(&self, now: Instant) -> bool {
        self.login
            .as_ref()
            .is_some_and(|login| now.saturating_duration_since(login.since) < REMEMBERED_FOR)
    }

    /// Called when the vault has just been opened: writes the remembered password into the
    /// `login` slot, if there is one and it is not too old. Not being able to is no reason to
    /// fail the opening.
    pub(super) fn adopt_login(&mut self, now: Instant) {
        let Some(login) = self.login.take() else {
            return;
        };
        if now.saturating_duration_since(login.since) >= REMEMBERED_FOR || !self.has_login_slot() {
            return;
        }
        let Some(open) = &mut self.open else { return };
        let mut next = open.working_copy();
        let done = next
            .set_slot(SlotKind::Login, login.password.as_bytes(), self.params)
            .map_err(Error::from)
            .and_then(|()| self.save_slots(next));
        if let Err(error) = done {
            eprintln!("sysdeck-keyringd: the login slot was not rewritten: {error:?}");
        }
    }

    /// Makes the vault open with `password` as the password of the login, or changes it.
    pub fn set_login_slot(&mut self, password: &[u8], now: Instant) -> Result<(), Error> {
        let params = self.params;
        let mut next = self.editable(now)?;
        next.set_slot(SlotKind::Login, password, params)?;
        self.save_slots(next)
    }

    /// Makes the vault stop opening with the password of the login. The last slot cannot go.
    pub fn remove_login_slot(&mut self, now: Instant) -> Result<(), Error> {
        let mut next = self.editable(now)?;
        next.remove_slot(SlotKind::Login)?;
        self.save_slots(next)
    }
}

#[cfg(test)]
mod tests;
