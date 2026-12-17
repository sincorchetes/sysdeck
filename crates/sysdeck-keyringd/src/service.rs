//! `org.sysdeck.Keyring1` on the session bus. Secrets come in and go out as pipes; what a
//! message carries is names, kinds, attributes and ids.

use std::{collections::HashMap, sync::Arc};

use sysdeck_vault::Kind;
use zbus::{Connection, DBusError, OwnedFd, interface, message::Header};
use zeroize::Zeroizing;

use crate::{
    pipe,
    shared::{Shared, unix_now},
    state::{self, Fields},
};

pub use sysdeck_core::keyring::{NAME, PATH};

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.sysdeck.Keyring1.Error")]
pub enum Failure {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoVault(String),
    Exists(String),
    Locked(String),
    Password(String),
    Missing(String),
    Invalid(String),
    Failed(String),
}

impl From<state::Error> for Failure {
    fn from(error: state::Error) -> Self {
        use state::Error::*;
        match error {
            NoVault => Self::NoVault("there is no vault yet".into()),
            VaultExists => Self::Exists("there is a vault already".into()),
            Locked => Self::Locked("the keyring is locked".into()),
            Password => Self::Password("that password opens nothing".into()),
            Missing => Self::Missing("there is no such entry".into()),
            Invalid(part) => Self::Invalid(format!("not allowed: {part:?}")),
            Vault(_) | Store(_) => Self::Failed("the vault could not be read or written".into()),
        }
    }
}

fn text(fd: OwnedFd) -> Result<Zeroizing<String>, Failure> {
    pipe::take(fd.into()).map_err(|why| Failure::Invalid(format!("not allowed: secret ({why:?})")))
}

fn kind(word: &str) -> Result<Kind, Failure> {
    Kind::parse(word).ok_or_else(|| Failure::Invalid("not allowed: kind".into()))
}

/// A line for the journal: who, and what. Never a secret.
fn note(header: &Header<'_>, what: &str) {
    let who = header.sender().map_or("?", |sender| sender.as_str());
    eprintln!("sysdeck-keyringd: {who} {what}");
}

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
        let shared = self.shared.clone();
        run_blocking(move || shared.with(|state, now| state.create(password.as_bytes(), now)))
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
        let shared = self.shared.clone();
        run_blocking(move || shared.with(|state, now| state.unlock(password.as_bytes(), now)))
            .await?;
        self.shared.woke.notify_one();
        announce(connection, "Unlocked").await;
        Ok(())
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
        let shared = self.shared.clone();
        run_blocking(move || shared.with(|state, now| state.set_password(password.as_bytes(), now)))
            .await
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

fn give(secret: &str) -> Result<OwnedFd, Failure> {
    pipe::give(secret)
        .map(Into::into)
        .map_err(|_| Failure::Failed("the secret could not be given".into()))
}

fn fields(
    name: &str,
    attributes: HashMap<String, String>,
    secret: OwnedFd,
    notes: OwnedFd,
) -> Result<Fields, Failure> {
    Ok(Fields {
        name: name.to_owned(),
        attributes: attributes.into_iter().collect(),
        secret: text(secret)?,
        notes: text(notes)?,
    })
}

/// The slow derivation of a key runs on a thread of its own, off the ones that answer the bus.
/// (The bus answers on its own executor, not on a Tokio runtime, so `spawn_blocking` is not
/// there to be had.)
async fn run_blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, state::Error> + Send + 'static,
) -> Result<T, Failure> {
    let (done, result) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(job());
    });
    result
        .await
        .map_err(|_| Failure::Failed("the work did not finish".into()))?
        .map_err(Failure::from)
}

#[cfg(test)]
mod tests;
