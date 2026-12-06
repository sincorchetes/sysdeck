//! The job that does what the panel asks. A folder can be on a network drive or have a
//! million entries, so nothing is read on the thread that draws: each request runs on its
//! own task (the disk's on a blocking one) and answers when it is done, and the panel drops
//! the answers it no longer wants.

use std::{path::PathBuf, sync::Arc};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task};

use crate::{
    ID,
    fs::Filesystem,
    model::{Kind, Listing, Preview},
    ops::{Operation, Report},
    send::{Cancel, Courier, Mail, Peer, Step, Trouble},
};

/// What a listing is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The folder the panel is in.
    Current,
    /// The folder above it, in the column on the left.
    Parent,
}

/// What the panel asks for. `id` comes back with the answer, so that an old one is told apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    List {
        id: u64,
        path: PathBuf,
        role: Role,
    },
    Preview {
        id: u64,
        path: PathBuf,
        kind: Kind,
    },
    Operate {
        operation: Operation,
    },
    /// The devices that files can be sent to.
    Devices,
    Send {
        peer: Peer,
        files: Vec<PathBuf>,
        cancel: Cancel,
    },
    /// Open a file with the user's program for it.
    Open {
        path: PathBuf,
        choose: bool,
    },
    Email {
        mail: Mail,
        files: Vec<PathBuf>,
    },
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Listed {
        id: u64,
        role: Role,
        result: Result<Listing, String>,
    },
    Previewed {
        id: u64,
        result: Result<Preview, String>,
    },
    Operated {
        result: Result<Report, String>,
    },
    Devices(Result<Vec<Peer>, Trouble>),
    /// How far the file being sent is.
    Progress(Step),
    /// The sending is over: how many files arrived, or why not.
    Sent(Result<usize, Trouble>),
    /// The mail client was opened with the message, or why not.
    Emailed(Result<(), Trouble>),
    /// The program was started for the file, or why not.
    Opened(Result<(), Trouble>),
}

/// The job, to be started once. It does what comes in `commands`, and ends when the panel
/// (the sender) or the UI is gone.
pub fn job(
    commands: mpsc::Receiver<Command>,
    disk: Arc<dyn Filesystem>,
    courier: Arc<dyn Courier>,
) -> Job {
    Job::new(ID, move |out| serve(commands, disk, courier, out))
}

pub async fn serve(
    mut commands: mpsc::Receiver<Command>,
    disk: Arc<dyn Filesystem>,
    courier: Arc<dyn Courier>,
    out: Outbox,
) {
    while let Some(command) = commands.recv().await {
        let (disk, courier, out) = (Arc::clone(&disk), Arc::clone(&courier), out.clone());
        tokio::spawn(async move {
            match command {
                Command::Devices => {
                    out.send(Message::Devices(courier.devices().await)).await;
                }
                Command::Send {
                    peer,
                    files,
                    cancel,
                } => deliver(courier.as_ref(), &out, (peer, files, cancel)).await,
                Command::Open { path, choose } => {
                    out.send(Message::Opened(courier.open(path, choose).await))
                        .await;
                }
                Command::Email { mail, files } => {
                    out.send(Message::Emailed(courier.email(mail, files).await))
                        .await;
                }
                command => on_disk(disk, command, &out).await,
            }
        });
    }
}

/// What the disk is asked, on a blocking task.
async fn on_disk(disk: Arc<dyn Filesystem>, command: Command, out: &Outbox) {
    let operating = matches!(command, Command::Operate { .. });
    let message = task::spawn_blocking(move || answer(disk.as_ref(), command))
        .await
        .unwrap_or_else(|e| Some(panic_message(&e, operating)));
    if let Some(message) = message {
        out.send(message).await;
    }
}

/// Sends the files, passing on how far each one is as it goes.
async fn deliver(
    courier: &dyn Courier,
    out: &Outbox,
    (peer, files, cancel): (Peer, Vec<PathBuf>, Cancel),
) {
    let (steps, mut seen) = mpsc::channel(16);
    let relay = {
        let out = out.clone();
        tokio::spawn(async move {
            while let Some(step) = seen.recv().await {
                if !out.send(Message::Progress(step)).await {
                    break;
                }
            }
        })
    };
    let result = courier.send(peer, files, steps, cancel).await;
    let _ = relay.await;
    out.send(Message::Sent(result)).await;
}

/// What the disk says to a request; nothing to one that is not for the disk.
pub(crate) fn answer(disk: &dyn Filesystem, command: Command) -> Option<Message> {
    Some(match command {
        Command::List { id, path, role } => Message::Listed {
            id,
            role,
            result: disk.list(&path).map_err(|e| e.to_string()),
        },
        Command::Preview { id, path, kind } => Message::Previewed {
            id,
            result: disk.preview(&path, kind).map_err(|e| e.to_string()),
        },
        Command::Operate { operation } => Message::Operated {
            result: disk.operate(&operation),
        },
        Command::Devices | Command::Send { .. } | Command::Open { .. } | Command::Email { .. } => {
            return None;
        }
    })
}

/// A task that died is told as a failed operation, which the panel is waiting for, or as a
/// failed preview, which it drops as stale if it is.
fn panic_message(error: &task::JoinError, operating: bool) -> Message {
    let reason = error.to_string();
    if operating {
        Message::Operated {
            result: Err(reason),
        }
    } else {
        Message::Previewed {
            id: 0,
            result: Err(reason),
        }
    }
}

#[cfg(test)]
mod tests;
