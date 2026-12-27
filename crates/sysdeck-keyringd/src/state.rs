//! What the service knows: whether the vault is there, whether it is unlocked, and the vault
//! when it is. No bus and no clock of its own: the times are the caller's.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use sysdeck_vault::{
    Kind, SlotKind, Vault,
    crypto::Params,
    entry::Invalid,
    store::{self, Stamp},
    vault::Error as VaultError,
};
use zeroize::Zeroizing;

mod change;
mod grants;
mod login;
mod network;
mod secrets;
mod unsaved;

pub use change::{Fields, Planned};
pub use grants::INTERNAL;
pub use login::REMEMBERED_FOR;
pub use network::{CONNECTION, SETTING, UUID};
pub use secrets::Detail;

/// The name of the one vault of the user.
pub const VAULT: &str = "main";

#[derive(Debug)]
pub enum Error {
    /// The service has no vault yet, or has one already.
    NoVault,
    VaultExists,
    /// The vault is locked: nothing can be listed, read or changed.
    Locked,
    /// The password opens nothing.
    Password,
    /// There is no such entry, or the entry is not of the kind the call needs.
    Missing,
    /// The last slot of the vault cannot go: nothing would open it.
    LastSlot,
    /// The file was written by another program since it was unlocked: nothing was saved. What was
    /// changed stays apart in memory only, for the export of the panel and for nothing else (not
    /// listed, not given to a client of Secret Service), until the vault is locked.
    Changed,
    Invalid(Invalid),
    Vault(VaultError),
    Store(store::Error),
    /// The thread that was doing it is gone.
    Interrupted,
}

impl From<VaultError> for Error {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Password => Self::Password,
            VaultError::Missing => Self::Missing,
            VaultError::LastSlot => Self::LastSlot,
            VaultError::Invalid(invalid) => Self::Invalid(invalid),
            other => Self::Vault(other),
        }
    }
}

impl From<store::Error> for Error {
    fn from(error: store::Error) -> Self {
        match error {
            store::Error::Changed => Self::Changed,
            other => Self::Store(other),
        }
    }
}

/// What a listing says of an entry: never the secret, never the notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub attributes: BTreeMap<String, String>,
}

pub struct State {
    file: PathBuf,
    params: Params,
    open: Option<Open>,
    /// A login password that did not open the vault, see `login.rs`.
    login: Option<login::Remembered>,
    /// How many times it was locked, so that what was said "for this time" can be forgotten.
    locks: u64,
}

struct Open {
    vault: Vault,
    /// When something was last asked, for the time that locks it by itself.
    touched: Instant,
    /// The file as it was when it was read or last written: a save is refused if it is not that.
    stamp: Stamp,
    /// What a save that was refused (`Changed`) tried to write, and what was changed after it. It
    /// is never read, listed or served: only `unsaved.rs` gives it, to the export of the panel.
    unsaved: Option<Vault>,
}

impl State {
    /// The keyring whose vault lives in `dir`, which is made if it is not there.
    pub fn in_folder(dir: &Path) -> Result<Self, Error> {
        store::prepare(dir)?;
        Ok(Self {
            file: store::path(dir, VAULT)?,
            params: Params::default(),
            open: None,
            login: None,
            locks: 0,
        })
    }

    /// The same with a cheaper derivation, for tests.
    pub fn with_params(mut self, params: Params) -> Self {
        self.params = params;
        self
    }

    pub fn exists(&self) -> bool {
        self.file.exists()
    }

    pub fn is_unlocked(&self) -> bool {
        self.open.is_some()
    }

    /// Makes the vault, opened by `password`, and leaves it unlocked.
    pub fn create(&mut self, password: &[u8], now: Instant) -> Result<(), Error> {
        self.create_with(SlotKind::Own, password, now)
    }

    /// Makes the vault with a first slot of this kind, opened by `password`, and leaves it
    /// unlocked.
    pub fn create_with(
        &mut self,
        slot: SlotKind,
        password: &[u8],
        now: Instant,
    ) -> Result<(), Error> {
        if self.exists() {
            return Err(Error::VaultExists);
        }
        let vault = Vault::create(slot, password, self.params)?;
        // Not a write: a vault that another program made since `exists` looked is not replaced.
        let stamp = store::create(&self.file, &vault.to_bytes()?).map_err(|error| match error {
            store::Error::Io(io) if io.kind() == std::io::ErrorKind::AlreadyExists => {
                Error::VaultExists
            }
            other => other.into(),
        })?;
        self.open = Some(Open {
            vault,
            touched: now,
            stamp,
            unsaved: None,
        });
        Ok(())
    }

    pub fn unlock(&mut self, password: &[u8], now: Instant) -> Result<(), Error> {
        let (bytes, stamp) = store::read_stamped(&self.file)?.ok_or(Error::NoVault)?;
        let (vault, _) = Vault::open(&bytes, password)?;
        self.open = Some(Open {
            vault,
            touched: now,
            stamp,
            unsaved: None,
        });
        self.adopt_login(now);
        Ok(())
    }

    /// Wipes the key: the vault is dropped, and what it held is zeroed with it.
    pub fn lock(&mut self) {
        self.open = None;
        self.locks = self.locks.wrapping_add(1);
        // A password of the login that is waiting is not kept while the vault is locked.
        self.login = None;
    }

    /// How many times it was locked since the service started.
    pub fn locks(&self) -> u64 {
        self.locks
    }

    /// Locks if nothing was asked for `limit`; true if it did.
    pub fn lock_if_idle(&mut self, now: Instant, limit: Duration) -> bool {
        let idle = self
            .open
            .as_ref()
            .is_some_and(|open| now.saturating_duration_since(open.touched) >= limit);
        if idle {
            self.lock();
        }
        idle
    }

    /// How long until it locks by itself, if it is unlocked.
    pub fn due_in(&self, now: Instant, limit: Duration) -> Option<Duration> {
        self.open
            .as_ref()
            .map(|open| limit.saturating_sub(now.saturating_duration_since(open.touched)))
    }

    fn vault(&mut self, now: Instant) -> Result<&mut Vault, Error> {
        let open = self.open.as_mut().ok_or(Error::Locked)?;
        open.touched = now;
        Ok(&mut open.vault)
    }

    /// Someone is using the keyring: the wait for the idle time starts again. Listing and the
    /// codes do not do this, since a panel that looks again and again is not a person.
    pub fn touch(&mut self, now: Instant) {
        if let Some(open) = &mut self.open {
            open.touched = now;
        }
    }

    fn peek(&self) -> Result<&Vault, Error> {
        self.open
            .as_ref()
            .map(|open| &open.vault)
            .ok_or(Error::Locked)
    }

    pub fn list(&self) -> Result<Vec<Item>, Error> {
        Ok(unsaved::items_of(self.peek()?))
    }

    pub fn secret(&mut self, id: &str, now: Instant) -> Result<Zeroizing<String>, Error> {
        let entry = self.vault(now)?.get(id).ok_or(Error::Missing)?;
        Ok(entry.secret.clone())
    }

    pub fn notes(&mut self, id: &str, now: Instant) -> Result<Zeroizing<String>, Error> {
        let entry = self.vault(now)?.get(id).ok_or(Error::Missing)?;
        Ok(entry.notes.clone())
    }

    /// The code of a one-time entry at `unix` seconds, and the seconds it still lasts.
    pub fn code(&self, id: &str, unix: u64) -> Result<(String, u64), Error> {
        let entry = self.peek()?.get(id).ok_or(Error::Missing)?;
        if entry.kind != Kind::Totp {
            return Err(Error::Missing);
        }
        let totp = entry.totp().map_err(|_| Error::Missing)?;
        Ok((totp.code(unix), totp.remaining(unix)))
    }

    /// Writes `next` if the file is still the one this vault was read from, and only then does
    /// it replace what is served. If the file changed, nothing is written and what is served stays
    /// what the file had: `next` is kept apart (`unsaved`) so that it can still be exported, and
    /// is never saved over what is there.
    fn save(&mut self, next: Vault) -> Result<(), Error> {
        let open = self.open.as_mut().ok_or(Error::Locked)?;
        match store::write_if_unchanged(&self.file, &next.to_bytes()?, &open.stamp) {
            Ok(stamp) => {
                open.stamp = stamp;
                open.vault = next;
                open.unsaved = None;
                Ok(())
            }
            Err(error) => {
                if matches!(error, store::Error::Changed) {
                    open.unsaved = Some(next);
                }
                Err(error.into())
            }
        }
    }
}

impl State {
    /// Saves a change of the ways in (a password that is new, or one that no longer opens), and
    /// then takes away the file from before the change: it still opens with the password that
    /// was just changed or taken away, which is what the change was for.
    fn save_slots(&mut self, next: Vault) -> Result<(), Error> {
        self.save(next)?;
        Ok(store::forget_previous(&self.file)?)
    }
}

#[cfg(test)]
mod changed_tests;
#[cfg(test)]
mod previous_tests;
#[cfg(test)]
mod tests;
