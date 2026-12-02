//! Sending files with BlueZ's OBEX service, on the session bus: a session with the device,
//! then each file as a transfer whose progress the service announces. The device's user
//! decides whether to take it, so a transfer that is never taken is given up.

use std::{
    collections::HashMap,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use tokio::{sync::mpsc, time::interval};
use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, OwnedVariant, Proxy,
    Variant,
    message::{Message, Type},
};

use super::{
    Cancel, Peer, Step, Trouble,
    bus::{Service, trouble},
};
use crate::model::clean;

const SERVICE: &str = "org.bluez.obex";
const CLIENT_PATH: &str = "/org/bluez/obex";
const CLIENT: &str = "org.bluez.obex.Client1";
const PUSH: &str = "org.bluez.obex.ObjectPush1";
const TRANSFER: &str = "org.bluez.obex.Transfer1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Every object of the service lives under here; one outside it is never called.
const OBJECTS: &str = "/org/bluez/obex/";
/// How long the device's user has to accept, and how long a transfer that has started may
/// stand still before it is given up.
const TO_ACCEPT: Duration = Duration::from_secs(120);
const STALLED: Duration = Duration::from_secs(60);
/// How often a request to stop is looked for.
const LOOK: Duration = Duration::from_millis(250);
/// Signals kept while the transfer is looked at, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

type Properties = HashMap<String, OwnedVariant>;

/// How long to wait for the device's user, and for a transfer that has stopped moving.
#[derive(Debug, Clone, Copy)]
pub(super) struct Patience {
    pub(super) to_accept: Duration,
    pub(super) stalled: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            to_accept: TO_ACCEPT,
            stalled: STALLED,
        }
    }
}

/// Sends `files` to `peer`, one after another; how many arrived is the answer.
pub(super) async fn send(
    connection: &Connection,
    peer: &Peer,
    files: &[PathBuf],
    steps: &mpsc::Sender<Step>,
    cancel: &Cancel,
    patience: &Patience,
) -> Result<usize, Trouble> {
    let session = open_session(connection, &peer.address).await?;
    let mut sent = 0;
    let mut outcome = Ok(());
    for (at, file) in files.iter().enumerate() {
        let place = (at + 1, files.len());
        outcome = push(connection, &session, file, place, (steps, cancel, patience)).await;
        if outcome.is_err() {
            break;
        }
        sent += 1;
    }
    let _ = remove_session(connection, &session).await;
    outcome.map(|()| sent)
}

async fn open_session(connection: &Connection, address: &str) -> Result<String, Trouble> {
    let arguments = HashMap::from([("Target", Variant::from("opp"))]);
    let path: OwnedObjectPath = proxy(connection, CLIENT_PATH, CLIENT)
        .await?
        .call("CreateSession", &(address, arguments))
        .await
        .map_err(|e| trouble(&e, Service::Obex))?;
    object(path.as_str()).map(str::to_owned)
}

/// One file: it is handed to the service, and then followed until it has arrived or not.
async fn push(
    connection: &Connection,
    session: &str,
    file: &Path,
    (number, total): (usize, usize),
    (steps, cancel, patience): (&mpsc::Sender<Step>, &Cancel, &Patience),
) -> Result<(), Trouble> {
    let text = file
        .to_str()
        .ok_or_else(|| Trouble::Other("the path is not text".into()))?;
    let rule = rule_for(session).map_err(|e| Trouble::Other(e.to_string()))?;
    let mut changes = MessageStream::for_match_rule(rule, connection, Some(QUEUED_SIGNALS))
        .await
        .map_err(|e| trouble(&e, Service::Obex))?;
    let (transfer, first): (OwnedObjectPath, Properties) = proxy(connection, session, PUSH)
        .await?
        .call("SendFile", &(text,))
        .await
        .map_err(|e| trouble(&e, Service::Obex))?;
    let transfer = object(transfer.as_str())?.to_owned();
    let name: String = clean(&file.file_name().unwrap_or_default().to_string_lossy());
    let mut now = Now::default();
    now.apply(&first);
    let step = |now: &Now| Step {
        file: name.clone(),
        number,
        total,
        sent: now.sent,
        size: now.size,
    };
    let _ = steps.send(step(&now)).await;
    let mut since = Instant::now();
    let mut look = interval(LOOK);
    loop {
        match now.status.as_str() {
            "complete" => {
                now.sent = now.size;
                let _ = steps.send(step(&now)).await;
                return Ok(());
            }
            "error" => return Err(Trouble::Refused),
            _ => {}
        }
        let limit = if now.status == "active" {
            patience.stalled
        } else {
            patience.to_accept
        };
        if cancel.is_cancelled() || since.elapsed() > limit {
            let _ = cancel_transfer(connection, &transfer).await;
            return Err(match () {
                () if cancel.is_cancelled() => Trouble::Cancelled,
                () if now.status == "active" => Trouble::Stalled,
                () => Trouble::NoAnswer,
            });
        }
        tokio::select! {
            _ = look.tick() => {}
            Some(Ok(message)) = changes.next() => {
                if let Some(changed) = changes_of(&message, &transfer) && now.apply(&changed) {
                    since = Instant::now();
                    let _ = steps.send(step(&now)).await;
                }
            }
        }
    }
}

/// The signals of everything under `session` that say a property changed.
fn rule_for(session: &str) -> zbus::Result<MatchRule<'_>> {
    MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)
        .path_namespace(session)
        .interface(PROPERTIES)
        .member("PropertiesChanged")
        .build()
}
/// What is known of a transfer.
#[derive(Debug, Default)]
struct Now {
    status: String,
    size: u64,
    sent: u64,
}

impl Now {
    /// Takes what changed; `true` if something that matters did.
    fn apply(&mut self, properties: &Properties) -> bool {
        let before = (self.status.clone(), self.size, self.sent);
        if let Some(status) = properties
            .get("Status")
            .and_then(|v| v.downcast_ref::<&str>().ok())
        {
            self.status = status.to_owned();
        }
        if let Some(size) = properties
            .get("Size")
            .and_then(|v| v.downcast_ref::<u64>().ok())
        {
            self.size = size;
        }
        if let Some(sent) = properties
            .get("Transferred")
            .and_then(|v| v.downcast_ref::<u64>().ok())
        {
            self.sent = sent;
        }
        before != (self.status.clone(), self.size, self.sent)
    }
}

/// The properties that changed in `message`, if it says so about `transfer` and its own
/// interface.
fn changes_of(message: &Message, transfer: &str) -> Option<Properties> {
    if message.header().path().map(|p| p.as_str()) != Some(transfer) {
        return None;
    }
    let (interface, changed, _): (String, Properties, Vec<String>) =
        message.body().deserialize().ok()?;
    (interface == TRANSFER).then_some(changed)
}

/// A path of the service: valid, and under its own tree.
fn object(path: &str) -> Result<&str, Trouble> {
    if path.starts_with(OBJECTS) && ObjectPath::try_from(path).is_ok() {
        Ok(path)
    } else {
        Err(Trouble::Other(format!(
            "not an object of the service: {path}"
        )))
    }
}

async fn proxy<'a>(
    connection: &'a Connection,
    path: &str,
    interface: &'static str,
) -> Result<Proxy<'a>, Trouble> {
    Proxy::new(connection, SERVICE, path.to_owned(), interface)
        .await
        .map_err(|e| trouble(&e, Service::Obex))
}

async fn remove_session(connection: &Connection, session: &str) -> Result<(), Trouble> {
    let path = ObjectPath::try_from(session).map_err(|e| Trouble::Other(e.to_string()))?;
    proxy(connection, CLIENT_PATH, CLIENT)
        .await?
        .call::<_, _, ()>("RemoveSession", &(path,))
        .await
        .map_err(|e| trouble(&e, Service::Obex))
}

async fn cancel_transfer(connection: &Connection, transfer: &str) -> Result<(), Trouble> {
    proxy(connection, transfer, TRANSFER)
        .await?
        .call::<_, _, ()>("Cancel", &())
        .await
        .map_err(|e| trouble(&e, Service::Obex))
}

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;
