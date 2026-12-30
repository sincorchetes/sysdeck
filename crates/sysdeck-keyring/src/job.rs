//! The job of the panel: asks the service how things are now and every so often, and does what
//! it is asked, on the session bus. Secrets go in pipes; the commands that hold one never print
//! it.

use std::{collections::BTreeMap, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use zbus::Connection;

use sysdeck_core::keyring::{batch, door};

use crate::{
    ID, client,
    import::{Preview, Tried},
    model::Snapshot,
    secret::Secret,
};

/// How often it looks when something has a code that runs out, and when nothing does.
pub const FAST: Duration = Duration::from_secs(1);
pub const SLOW: Duration = Duration::from_secs(3);

/// What an entry holds, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields {
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    /// `None` on a change keeps what is there.
    pub secret: Option<Secret>,
    pub notes: Option<Secret>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Refresh,
    /// The user is there: the service starts counting its idle time again.
    Touch,
    /// Makes the vault; with `login` it opens with the password of the login, which is the
    /// one typed.
    Create {
        password: Secret,
        login: bool,
    },
    /// The vault also opens with the password of the login, which is the one typed.
    SetLoginSlot(Secret),
    RemoveLoginSlot,
    Unlock(Secret),
    Lock,
    SetPassword(Secret),
    Add {
        kind: String,
        fields: Fields,
    },
    Change {
        id: String,
        fields: Fields,
    },
    Delete {
        id: String,
        name: String,
    },
    /// Reads a file of another manager and says what is in it; nothing is written.
    ReadImport {
        path: String,
        /// What opens a protected file; both empty for one that is not.
        password: Option<Secret>,
        key_file: String,
        /// The user said to go on with a file that asks more than the usual profile.
        confirmed: bool,
    },
    /// Writes every entry as a KDBX file protected by `password`, where `path` says.
    Export {
        path: String,
        password: Secret,
    },
    /// Adds and replaces these, all or none, in one write.
    Import {
        items: Vec<batch::Item>,
    },
    /// The secret of an entry, or the code of a one-time one, for the clipboard.
    Copy {
        id: String,
        name: String,
        code: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Created,
    Unlocked,
    Locked,
    PasswordSet,
    LoginSlotSet,
    LoginSlotRemoved,
    Added(String),
    Changed(String),
    Deleted(String),
    Copied {
        name: String,
        text: Secret,
    },
    /// What a file holds; the box that asks what to do with it opens.
    Prepared(Box<Preview>),
    Imported {
        added: u32,
        replaced: u32,
    },
    Exported {
        count: usize,
    },
    Refreshed,
}

/// Why it was not, by what the service said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The service is not running and cannot be started.
    NoService,
    NoVault,
    Exists,
    Locked,
    Password,
    Missing,
    /// The last way in of the vault cannot be taken away.
    LastSlot,
    /// The file was written by another program since the keyring was unlocked: nothing was
    /// saved.
    Changed,
    Invalid,
    /// The file could not be read or is not one that is read, and why.
    Import(String),
    /// The file could not be written, and why.
    Export(String),
    /// The file is protected: the panel asks for what opens it. `tried` says what was tried.
    NeedsPassword {
        path: String,
        tried: Tried,
        /// The user already said to go on with a heavy file.
        confirmed: bool,
    },
    /// The file asks more of the machine than the usual profile: the panel asks first.
    Heavy {
        path: String,
        memory_mib: u64,
        lanes: u64,
    },
    Other(String),
}

#[derive(Debug)]
pub enum Message {
    State(Result<Snapshot, Failure>),
    Done(Result<Done, Failure>),
}

pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match through_the_door().await {
            Ok(connection) => watch(connection, commands, out).await,
            Err(failure) => {
                let _ = out.send(Message::State(Err(failure))).await;
            }
        }
    })
}

/// The keyring as its owner: through its door, not the bus (`docs/design/keyring.md`, "The door").
/// The bus only starts the service.
async fn through_the_door() -> Result<Connection, Failure> {
    let session = Connection::session()
        .await
        .map_err(|error| Failure::Other(error.to_string()))?;
    let runtime = door::runtime().ok_or_else(|| Failure::Other("no runtime folder".into()))?;
    door::connection(&session, &runtime, || {})
        .await
        .map_err(|error| Failure::Other(error.to_string()))
}

/// Reports how things are now, after each command and every `FAST` or `SLOW`, and carries the
/// commands out.
pub async fn watch(connection: Connection, mut commands: mpsc::Receiver<Command>, out: Outbox) {
    loop {
        let state = client::read(&connection).await;
        let every = match &state {
            Ok(snapshot) if !snapshot.codes.is_empty() => FAST,
            _ => SLOW,
        };
        if !out.send(Message::State(state)).await {
            return;
        }
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else { return };
                let done = client::run(&connection, command).await;
                if !out.send(Message::Done(done)).await {
                    return;
                }
            }
            () = out.rest(every) => {}
        }
    }
}

#[cfg(test)]
mod changed_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod login_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod tests;
