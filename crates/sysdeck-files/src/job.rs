//! The job that reads the disk for the panel. A folder can be on a network drive or have a
//! million entries, so nothing is read on the thread that draws: each request runs on its
//! own blocking task and answers when it is done, and the panel drops the answers it no
//! longer wants.

use std::{path::PathBuf, sync::Arc};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task};

use crate::{
    ID,
    fs::Filesystem,
    model::{Kind, Listing, Preview},
    ops::{Operation, Report},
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
    List { id: u64, path: PathBuf, role: Role },
    Preview { id: u64, path: PathBuf, kind: Kind },
    Operate { operation: Operation },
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
}

/// The job, to be started once. It does what comes in `commands`, and ends when the panel
/// (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>, disk: Arc<dyn Filesystem>) -> Job {
    Job::new(ID, move |out| serve(commands, disk, out))
}

pub async fn serve(mut commands: mpsc::Receiver<Command>, disk: Arc<dyn Filesystem>, out: Outbox) {
    while let Some(command) = commands.recv().await {
        let (disk, out) = (Arc::clone(&disk), out.clone());
        tokio::spawn(async move {
            let operating = matches!(command, Command::Operate { .. });
            let message = task::spawn_blocking(move || answer(disk.as_ref(), command))
                .await
                .unwrap_or_else(|e| panic_message(&e, operating));
            out.send(message).await;
        });
    }
}

/// What the disk says to a request.
pub(crate) fn answer(disk: &dyn Filesystem, command: Command) -> Message {
    match command {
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
    }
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
