//! The job that keeps the panel up to date and does what it is asked.
//!
//! One job owns the connection to the bus for as long as the panel lives. Commands run on their own
//! tasks, as a lookup can take seconds and a polkit question longer.

use std::time::Duration;

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use zbus::Connection;

use crate::{
    ID,
    bus::{Command, Outcome, Resolver},
    model::{Answer, Snapshot},
};

/// How often the state is read: the statistics move, and the servers change with the network.
pub const REFRESH: Duration = Duration::from_secs(5);
/// How long after a change it is read again.
pub const AFTER_COMMAND: Duration = Duration::from_millis(300);

/// What the job tells the panel.
#[derive(Debug)]
// A reading is sent once in a while and moved once: boxing it would only add noise.
#[allow(clippy::large_enum_variant)]
pub enum Message {
    Snapshot(Result<Snapshot, String>),
    /// What a lookup came to.
    Looked(Result<Answer, String>),
    /// A command that has no answer finished: `Ok`, or the reason it did not work.
    Done(Result<(), String>),
}

/// The job, to be started once. It ends when the panel (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match Connection::system().await {
            Ok(connection) => watch(Resolver::new(connection), commands, out, REFRESH).await,
            Err(e) => {
                out.send(Message::Snapshot(Err(e.to_string()))).await;
            }
        }
    })
}

/// Reports the state now and every `refresh`, and carries out the commands as they come.
pub async fn watch(
    resolver: Resolver,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    refresh: Duration,
) {
    let (done, mut finished) = mpsc::channel::<()>(8);
    loop {
        if !out.send(Message::Snapshot(resolver.snapshot().await)).await {
            return;
        }
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else { return };
                if command != Command::Refresh {
                    tokio::spawn(act(resolver.clone(), command, out.clone(), done.clone()));
                }
            }
            Some(()) = finished.recv() => tokio::time::sleep(AFTER_COMMAND).await,
            () = tokio::time::sleep(refresh) => {}
        }
    }
}

async fn act(resolver: Resolver, command: Command, out: Outbox, done: mpsc::Sender<()>) {
    let rereads = command.rereads();
    let result = resolver.run(&command).await;
    let ok = result.is_ok();
    let message = match result {
        Ok(Outcome::Answer(answer)) => Message::Looked(Ok(answer)),
        Ok(Outcome::Done) => Message::Done(Ok(())),
        Err(reason) if matches!(command, Command::Lookup(_)) => Message::Looked(Err(reason)),
        Err(reason) => Message::Done(Err(reason)),
    };
    out.send(message).await;
    if ok && rereads {
        let _ = done.send(()).await;
    }
}

#[cfg(test)]
mod tests;
