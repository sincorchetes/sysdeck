//! What the methods of the service share: reading a secret from its pipe, the kind of an entry,
//! the line for the journal, and the fields of an entry.

use std::{collections::HashMap, sync::Arc};

use sysdeck_vault::{Kind, SlotKind};
use zbus::{OwnedFd, message::Header};
use zeroize::Zeroizing;

use super::{Failure, NAME, PATH};
use crate::{
    owners::{self, Owners},
    pipe,
    prompt::{Nobody, Prompter},
    shared::Shared,
    state::{Fields, Planned},
};
use sysdeck_core::keyring::batch;
use zbus::Connection;

/// Who a call that came at the door is, in the journal: it has no name of a bus.
const AT_THE_DOOR: &str = "an owner at the door";

/// Id, kind, name and attributes of an entry, as `List` gives them.
pub(super) type Row = (String, String, String, HashMap<String, String>);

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

/// The service: the vault, who may use it, and who asks the user for its password.
pub struct Service {
    pub(super) shared: Arc<Shared>,
    owners: Arc<dyn Owners>,
    pub(super) prompter: Arc<dyn Prompter>,
    /// Where `Locked` and `Unlocked` are said: the bus, where the bar listens, also for a call
    /// that came on a connection of the door. `None` is the connection of the call.
    pub(super) heard_on: Option<Connection>,
}

impl Service {
    /// With nobody to ask for the password: `UnlockWithPrompt` says there is no prompter.
    pub fn new(shared: Arc<Shared>, owners: Arc<dyn Owners>) -> Self {
        Self {
            shared,
            owners,
            prompter: Arc::new(Nobody),
            heard_on: None,
        }
    }

    /// Asks the user for the password through `prompter`: the one the service was told is the
    /// prompter that came in at the door (`prompt::Inside`), never whoever holds its name.
    pub fn with_prompter(self, prompter: Arc<dyn Prompter>) -> Self {
        Self { prompter, ..self }
    }

    /// Says `Locked` and `Unlocked` on `bus`, whatever connection the call came on: the service
    /// that the door serves, whose connections are each one owner's.
    pub fn heard_on(self, bus: Connection) -> Self {
        Self {
            heard_on: Some(bus),
            ..self
        }
    }

    /// Where to say what changed, for a call that came on `connection`.
    pub(super) fn announced_on<'a>(&'a self, connection: &'a Connection) -> &'a Connection {
        self.heard_on.as_ref().unwrap_or(connection)
    }

    /// Lets the call through if its sender is an owner; if not, the journal says who and why,
    /// and the answer is `NotOwner`.
    pub(super) async fn gate(&self, header: &Header<'_>) -> Result<(), Failure> {
        let sender = who(header);
        self.owners.check(sender).await.map_err(|denied| {
            let why = owners::reason(&denied);
            eprintln!("sysdeck-keyringd: {sender} is refused: {why}");
            Failure::NotOwner(why)
        })
    }

    /// `gate`, and then the line for the journal of what the owner does.
    pub(super) async fn enter(&self, header: &Header<'_>, what: &str) -> Result<(), Failure> {
        self.gate(header).await?;
        note(header, what);
        Ok(())
    }

    /// The vault is open: wakes the timer of idleness and tells whoever listens.
    pub(super) async fn opened(&self, connection: &Connection) {
        self.shared.woke.notify_one();
        announce(self.announced_on(connection), "Unlocked").await;
    }
}

pub(super) fn text(fd: OwnedFd) -> Result<Zeroizing<String>, Failure> {
    pipe::take(fd.into()).map_err(|why| Failure::Invalid(format!("not allowed: secret ({why:?})")))
}

pub(super) fn kind(word: &str) -> Result<Kind, Failure> {
    Kind::parse(word).ok_or_else(|| Failure::Invalid("not allowed: kind".into()))
}

/// Who sent a call. The bus puts the sender in every message; a call with none came peer to peer,
/// at the door, where it is the owners of the service that say (`CameIn`), and any other tells
/// nobody by no name.
pub(super) fn who<'a>(header: &'a Header<'_>) -> &'a str {
    header
        .sender()
        .map_or(AT_THE_DOOR, |sender| sender.as_str())
}

/// A line for the journal: who, and what. Never a secret.
pub(super) fn note(header: &Header<'_>, what: &str) {
    eprintln!("sysdeck-keyringd: {} {what}", who(header));
}

pub(super) fn give(secret: &str) -> Result<OwnedFd, Failure> {
    pipe::give(secret)
        .map(Into::into)
        .map_err(|_| Failure::Failed("the secret could not be given".into()))
}

pub(super) fn fields(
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

/// The kind of a slot, by its word.
pub(super) fn slot_kind(word: &str) -> Result<SlotKind, Failure> {
    match word {
        "own" => Ok(SlotKind::Own),
        "login" => Ok(SlotKind::Login),
        "recovery" => Ok(SlotKind::Recovery),
        _ => Err(Failure::Invalid("not allowed: slot".into())),
    }
}

/// The word of a kind of slot.
pub(super) fn slot_word(kind: SlotKind) -> String {
    match kind {
        SlotKind::Own => "own",
        SlotKind::Login => "login",
        SlotKind::Recovery => "recovery",
    }
    .to_owned()
}

/// What a batch says, as the vault would take it: a kind that holds a secret of the user (never a
/// network's), and the same limits as an entry that comes by `Add`.
pub(super) fn plan(fd: OwnedFd) -> Result<Vec<Planned>, Failure> {
    let bytes = pipe::take_up_to(fd.into(), batch::MAX_BATCH)
        .map_err(|why| Failure::Invalid(format!("not allowed: batch ({why:?})")))?;
    let items = batch::decode(&bytes)
        .map_err(|why| Failure::Invalid(format!("not allowed: batch ({why:?})")))?;
    items
        .into_iter()
        .map(|item| {
            let kind = kind(&item.kind).and_then(|kind| match kind {
                Kind::Network => Err(Failure::Invalid("not allowed: kind".into())),
                other => Ok(other),
            })?;
            Ok(Planned {
                replaces: item.replaces,
                kind,
                fields: Fields {
                    name: item.name,
                    attributes: item.attributes,
                    secret: item.secret,
                    notes: item.notes,
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod who_tests {
    use zbus::message::Message;

    use super::*;

    #[test]
    fn a_call_is_said_by_its_sender_or_as_at_the_door() {
        let on_the_bus = Message::method_call(PATH, "List")
            .sender(":1.42")
            .build(&())
            .unwrap();
        assert_eq!(who(&on_the_bus.header()), ":1.42");
        let at_the_door = Message::method_call(PATH, "List").build(&()).unwrap();
        assert_eq!(who(&at_the_door.header()), AT_THE_DOOR);
    }
}
