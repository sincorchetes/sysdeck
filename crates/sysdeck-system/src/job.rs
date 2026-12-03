//! The job that keeps the panel up to date and does what it is asked.
//!
//! One job owns the connection to the bus for as long as the panel lives. Commands run on their
//! own tasks, as a polkit question can take a while to answer.

use std::time::Duration;

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use zbus::Connection;

use crate::{
    ID,
    bus::{Command, System},
    model::Snapshot,
};

/// How often the state is read: the clock moves, and someone else may change the rest.
pub const REFRESH: Duration = Duration::from_secs(5);
/// How long after a change it is read again, for systemd to have written it.
pub const AFTER_COMMAND: Duration = Duration::from_millis(500);

/// What the job tells the panel.
#[derive(Debug)]
// A reading is sent once in a while and moved once: boxing it would only add noise.
#[allow(clippy::large_enum_variant)]
pub enum Message {
    Snapshot(Result<Snapshot, String>),
    /// A command finished: `Ok`, or the reason it did not work.
    Done(Result<(), String>),
}

/// The job, to be started once. It does what comes in `commands`, and ends when the panel
/// (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match Connection::system().await {
            Ok(connection) => watch(System::new(connection), commands, out, REFRESH).await,
            Err(e) => {
                out.send(Message::Snapshot(Err(e.to_string()))).await;
            }
        }
    })
}

/// Reports the state now and every `refresh`, and carries out the commands as they come.
pub async fn watch(
    system: System,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    refresh: Duration,
) {
    let (done, mut finished) = mpsc::channel::<()>(8);
    loop {
        if !out.send(Message::Snapshot(system.snapshot().await)).await {
            return;
        }
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else { return };
                if command.rereads() {
                    tokio::spawn(act(system.clone(), command, out.clone(), done.clone()));
                }
            }
            Some(()) = finished.recv() => tokio::time::sleep(AFTER_COMMAND).await,
            () = tokio::time::sleep(refresh) => {}
        }
    }
}

async fn act(system: System, command: Command, out: Outbox, done: mpsc::Sender<()>) {
    let result = system.run(&command).await;
    let ok = result.is_ok();
    out.send(Message::Done(result)).await;
    if ok {
        let _ = done.send(()).await;
    }
}

#[cfg(test)]
mod tests;
