//! Opening the vault with the password of the login: the `login` slot, and what happens when
//! that password changed (`docs/design/keyring.md`, "Stage 6").

use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use sysdeck_vault::{SlotKind, Vault};
use zeroize::Zeroizing;

use super::{Error, State, store};

/// How long a login password that did not open the vault is remembered, in memory only, to be
/// written into the `login` slot once the vault is opened and the user types it again.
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
    /// has a `login` slot** (the user made one), the password is remembered, so that once the
    /// vault is opened and the user types the same password as the new one of the login, the
    /// slot is rewritten with it (`adopt_login`). If it is open already nothing is done, and a
    /// vault with no `login` slot never remembers anything.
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

    /// Called once the vault is open, with what the user typed as the new password of the login:
    /// the remembered password is written into the `login` slot **only if the two are the
    /// same**, the slot is there and it is not too old (finding A-03 of the audit of
    /// 2026-12-29: whatever program of the user gives the helper a password would otherwise
    /// choose the slot, and with it a way to open the vault). The remembered password is
    /// forgotten whatever is typed. `Ok(true)` if the slot was written.
    pub fn adopt_login(&mut self, typed: &str, now: Instant) -> Result<bool, Error> {
        let Some(login) = self.login.take() else {
            return Ok(false);
        };
        let fresh = now.saturating_duration_since(login.since) < REMEMBERED_FOR;
        if !fresh || !same_password(&login.password, typed) || !self.has_login_slot() {
            return Ok(false);
        }
        let params = self.params;
        let open = self.open.as_mut().ok_or(Error::Locked)?;
        let mut next = open.working_copy();
        next.set_slot(SlotKind::Login, login.password.as_bytes(), params)?;
        self.save_slots(next)?;
        Ok(true)
    }

    /// Forgets the password of the login that was remembered: the user did not confirm it.
    pub fn forget_login(&mut self) {
        self.login = None;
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

/// Whether two passwords are the same, compared through their digests so that how long the
/// comparison takes says nothing of where they differ.
fn same_password(remembered: &str, typed: &str) -> bool {
    Sha256::digest(remembered.as_bytes()) == Sha256::digest(typed.as_bytes())
}

#[cfg(test)]
mod tests;
