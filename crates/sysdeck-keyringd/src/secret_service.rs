//! The Secret Service, `org.freedesktop.secrets`, on the session bus: the one collection, `main`
//! (alias `default`), over the passwords and secrets of the vault. A program is let in by
//! `access` before it reads or writes anything. See `docs/design/keyring.md`, "Stage 7".
//!
//! Secrets travel in messages here, as the specification says (`plain` session): the exception
//! is written in the record, and it is served only while the switch is on.

use std::{
    collections::{HashSet, VecDeque},
    sync::{Arc, Mutex},
};

use sysdeck_core::keyring::prompt::Action;
use sysdeck_vault::entry::is_id;
use zbus::{Connection, ObjectPath, ObjectServer, OwnedObjectPath, message::Header};

use crate::{access::Access, prompt::Prompter, shared::Shared};

mod collection;
mod entries;
mod error;
mod item;
mod prompt;
mod serve;
mod service;
mod session;
mod transfer;

pub use error::Failure;
#[cfg(test)]
use serve::serve_with_context;
pub use serve::{Claim, serve};

pub const NAME: &str = "org.freedesktop.secrets";
pub const SERVICE_PATH: &str = "/org/freedesktop/secrets";
pub const COLLECTION_PATH: &str = "/org/freedesktop/secrets/collection/main";
pub const ALIAS_PATH: &str = "/org/freedesktop/secrets/aliases/default";
/// What the specification says for "no object".
pub const NONE: &str = "/";

pub fn item_path(id: &str) -> String {
    format!("{COLLECTION_PATH}/{id}")
}

/// The id of the entry that an item path names, if it names one.
pub fn item_id(path: &str) -> Option<&str> {
    path.strip_prefix(COLLECTION_PATH)?
        .strip_prefix('/')
        .filter(|id| is_id(id))
}

pub fn object(path: &str) -> OwnedObjectPath {
    ObjectPath::try_from(path)
        .map(Into::into)
        .unwrap_or_else(|_| ObjectPath::from_static_str_unchecked(NONE).into())
}

/// What every object of the service shares.
pub struct Context {
    pub shared: Arc<Shared>,
    pub access: Access,
    pub prompter: Arc<dyn Prompter>,
    pub sessions: session::Sessions,
    /// The items that have an object on the bus: only those a program has asked for.
    pub known: Mutex<HashSet<String>>,
    /// The prompts that wait for their client to call them, oldest first.
    pub prompts: Mutex<VecDeque<String>>,
    /// The runtime of the service, for what has to go on after a method has answered.
    pub runtime: tokio::runtime::Handle,
}

impl Context {
    pub fn new(shared: Arc<Shared>, access: Access, prompter: Arc<dyn Prompter>) -> Self {
        Self {
            shared,
            access,
            prompter,
            sessions: session::Sessions::default(),
            known: Mutex::default(),
            prompts: Mutex::default(),
            runtime: tokio::runtime::Handle::current(),
        }
    }

    /// Lets the program of `sender` through for `action`, or says why not.
    pub async fn allow(&self, sender: &str, action: Action) -> Result<(), Failure> {
        Ok(self.access.check(sender, action).await?)
    }

    /// Whether whoever reads a property may already read the secrets: what an item says of itself
    /// goes to no other program, and nobody is asked for it (IMP-05). A property read for no call
    /// (`None`, as for a signal of a change) shows nothing.
    pub async fn sees(&self, header: Option<&Header<'_>>) -> bool {
        match header.and_then(|header| header.sender()) {
            Some(sender) => self.access.peek(sender.as_str(), Action::Read).await,
            None => false,
        }
    }

    /// The object of an item, made on the bus the first time a program asks for it.
    pub async fn present(self: &Arc<Self>, server: &ObjectServer, id: &str) -> OwnedObjectPath {
        let path = item_path(id);
        let new = self
            .known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_owned());
        if new {
            let item = item::Item::new(self.clone(), id);
            let _ = server.at(path.as_str(), item).await;
        }
        object(&path)
    }

    /// The object of an item that is gone.
    pub async fn forget(&self, server: &ObjectServer, id: &str) {
        self.known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
        let _ = server.remove::<item::Item, _>(item_path(id).as_str()).await;
    }

    pub fn is_open(&self) -> bool {
        self.shared.with(|state, _| state.is_unlocked())
    }
}

/// Tells the panel and the others that the keyring was opened (by this service).
pub async fn announce_unlocked(connection: &Connection, shared: &Shared) {
    shared.woke.notify_one();
    crate::service::announce(connection, "Unlocked").await;
}

#[cfg(test)]
mod tests;
