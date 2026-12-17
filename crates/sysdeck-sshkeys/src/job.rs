//! The job of the panel: reads the keys now, again every so often and after each command,
//! and does what it is asked on a thread of its own, since making a key or opening a locked
//! one takes a while.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use ssh_key::PrivateKey;
use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task::spawn_blocking};

use crate::{
    ID, agent,
    kex::{self, Kex},
    model::Snapshot,
    secret::Passphrase,
    store::{self, Spec},
};

/// How often the folder is read when nothing has been asked.
pub const REFRESH: Duration = Duration::from_secs(20);

/// Where the keys are, and the agent of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub socket: Option<PathBuf>,
    /// The folder as the user wrote it, to say where the keys are.
    pub shown: String,
    /// What the OpenSSH of the machine does about a quantum computer, found out once when the
    /// panel opens.
    pub kex: Kex,
}

impl Place {
    /// `~/.ssh` of the user, and `$SSH_AUTH_SOCK`.
    pub fn of_user() -> Option<Self> {
        Self::from(std::env::var_os("HOME"), std::env::var_os("SSH_AUTH_SOCK"))
    }

    /// The place for these values of `$HOME` and `$SSH_AUTH_SOCK`; none without a home.
    pub(crate) fn from(
        home: Option<std::ffi::OsString>,
        socket: Option<std::ffi::OsString>,
    ) -> Option<Self> {
        let home = home.filter(|home| !home.is_empty())?;
        Some(Self {
            folder: Path::new(&home).join(".ssh"),
            socket: socket
                .filter(|socket| !socket.is_empty())
                .map(PathBuf::from),
            shown: "~/.ssh".to_owned(),
            kex: Kex::default(),
        })
    }
}

/// What the user can ask. A key is asked for by its name and the fingerprint the user saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Refresh,
    Generate(Spec),
    Delete {
        name: String,
        fingerprint: String,
    },
    SetComment {
        name: String,
        fingerprint: String,
        comment: String,
    },
    ChangePassphrase {
        name: String,
        fingerprint: String,
        old: Passphrase,
        new: Passphrase,
    },
    AddToAgent {
        name: String,
        fingerprint: String,
        passphrase: Passphrase,
    },
    RemoveFromAgent {
        name: String,
        fingerprint: String,
    },
}

/// What was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Made(String),
    Deleted(String),
    Commented(String),
    Passphrase(String),
    Loaded(String),
    Refreshed,
    Unloaded(String),
}

/// Why it was not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Store(store::Error),
    Agent(agent::Error),
}

impl From<store::Error> for Failure {
    fn from(error: store::Error) -> Self {
        Self::Store(error)
    }
}

impl From<agent::Error> for Failure {
    fn from(error: agent::Error) -> Self {
        Self::Agent(error)
    }
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    State(Result<Snapshot, String>),
    Done(Result<Done, Failure>),
}

pub fn job(commands: mpsc::Receiver<Command>, place: Option<Place>) -> Job {
    Job::new(ID, move |out| async move {
        match place {
            Some(mut place) => {
                // Asked of `ssh` once: what an installed OpenSSH can do does not change while
                // the panel is open.
                if let Some(home) = place.folder.parent().map(Path::to_path_buf) {
                    place.kex = spawn_blocking(move || kex::check(&home))
                        .await
                        .unwrap_or_default();
                }
                watch(place, commands, out, REFRESH).await;
            }
            None => {
                let _ = out
                    .send(Message::State(Err("HOME is not set".to_owned())))
                    .await;
            }
        }
    })
}

async fn read(place: &Place) -> Result<Snapshot, String> {
    let folder = place.folder.clone();
    let keys = spawn_blocking(move || store::list(&folder))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:?}"))?;
    let agent = agent::identities(place.socket.as_deref()).await.ok();
    Ok(Snapshot {
        keys,
        agent,
        folder: place.shown.clone(),
        kex: place.kex.clone(),
    })
}

/// Reports the keys now, after each command and every `refresh`, and carries the commands out.
pub async fn watch(
    place: Place,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    refresh: Duration,
) {
    loop {
        if !out.send(Message::State(read(&place).await)).await {
            return;
        }
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else { return };
                let done = run(&place, command).await;
                if !out.send(Message::Done(done)).await {
                    return;
                }
            }
            () = out.rest(refresh) => {}
        }
    }
}

/// Opens the private key of `name`, with the passphrase if it has one.
fn open_private(
    folder: &Path,
    name: &str,
    fingerprint: &str,
    passphrase: &Passphrase,
) -> Result<PrivateKey, store::Error> {
    store::private_key(folder, name, fingerprint, passphrase)
}

async fn run(place: &Place, command: Command) -> Result<Done, Failure> {
    let folder = place.folder.clone();
    let blocking = |work: Box<dyn FnOnce() -> Result<Done, store::Error> + Send>| async move {
        spawn_blocking(work)
            .await
            .map_err(|e| Failure::Store(store::Error::Other(e.to_string())))?
            .map_err(Failure::from)
    };
    match command {
        Command::Refresh => Ok(Done::Refreshed),
        Command::Generate(spec) => {
            blocking(Box::new(move || {
                store::generate(&folder, &spec).map(|key| Done::Made(key.name))
            }))
            .await
        }
        Command::Delete { name, fingerprint } => {
            blocking(Box::new(move || {
                store::delete(&folder, &name, &fingerprint).map(|()| Done::Deleted(name))
            }))
            .await
        }
        Command::SetComment {
            name,
            fingerprint,
            comment,
        } => {
            blocking(Box::new(move || {
                store::set_comment(&folder, &name, &fingerprint, &comment)
                    .map(|()| Done::Commented(name))
            }))
            .await
        }
        Command::ChangePassphrase {
            name,
            fingerprint,
            old,
            new,
        } => {
            blocking(Box::new(move || {
                store::change_passphrase(&folder, &name, &fingerprint, &old, &new)
                    .map(|()| Done::Passphrase(name))
            }))
            .await
        }
        Command::AddToAgent {
            name,
            fingerprint,
            passphrase,
        } => {
            let (shown, wanted) = (name.clone(), fingerprint.clone());
            let key = spawn_blocking(move || open_private(&folder, &name, &wanted, &passphrase))
                .await
                .map_err(|e| Failure::Store(store::Error::Other(e.to_string())))??;
            agent::add(place.socket.as_deref(), &key).await?;
            Ok(Done::Loaded(shown))
        }
        Command::RemoveFromAgent { name, fingerprint } => {
            let (shown, wanted) = (name.clone(), fingerprint);
            let public = spawn_blocking(move || store::public_key(&folder, &name, &wanted))
                .await
                .map_err(|e| Failure::Store(store::Error::Other(e.to_string())))??;
            agent::remove(place.socket.as_deref(), &public).await?;
            Ok(Done::Unloaded(shown))
        }
    }
}

#[cfg(test)]
mod tests;
