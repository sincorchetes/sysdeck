//! The job that keeps the panel up to date and does what it is asked.
//!
//! One job owns the connection to the bus for as long as the panel lives. That matters:
//! BlueZ ties a scan to the program that started it and stops it when that program leaves
//! the bus, so a connection per command would end the scan the moment it was started.

use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use zbus::{Connection, MessageStream};

use crate::{
    ID,
    agent::Request,
    bluez::{Bluez, Command, Failure},
    model::Snapshot,
};

/// How often the state is read even when BlueZ has said nothing, in case it missed a
/// change or restarted.
pub const REFRESH: Duration = Duration::from_secs(15);
/// How long to wait after a change before reading, so that the burst of signals that a
/// scan makes (every device reports its signal strength) costs one reading.
pub const SETTLE: Duration = Duration::from_millis(250);

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Failure>),
    /// A command finished: `Ok`, or the reason it did not work.
    Done(Command, Result<(), String>),
    /// Something BlueZ wants from the user while a pairing goes on.
    Ask(Request),
}

/// The job, to be started once. It does what comes in `commands`, and ends when the
/// panel (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match Connection::system().await {
            Ok(connection) => watch(Bluez::new(connection), commands, out, REFRESH).await,
            Err(e) => {
                let failure = Failure::Other(e.to_string());
                out.send(Message::Snapshot(Err(failure))).await;
            }
        }
    })
}

/// Reports the state now, again after each change BlueZ announces and every `refresh`,
/// and carries out the commands as they come, each on its own task.
pub async fn watch(
    bluez: Bluez,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    refresh: Duration,
) {
    // Serving the agent only puts an object on our own connection; if that cannot be
    // done, a pairing says so when it finds BlueZ cannot reach the agent.
    let _ = bluez.serve_agent(out.clone()).await;
    // Subscribe before the first reading so that no change falls between the two.
    let mut changes = match bluez.changes().await {
        Ok(changes) => changes,
        Err(e) => {
            let failure = Failure::Other(e.to_string());
            out.send(Message::Snapshot(Err(failure))).await;
            return;
        }
    };
    let mut reload = true;
    loop {
        if reload && !report(&bluez, &out).await {
            return;
        }
        // A command changes the state, which BlueZ announces: no reading of its own.
        reload = true;
        tokio::select! {
            change = changes.next() => {
                if change.is_none() {
                    return;
                }
                settle(&mut changes).await;
            }
            command = commands.recv() => {
                let Some(command) = command else { return };
                tokio::spawn(act(bluez.clone(), command, out.clone()));
                reload = false;
            }
            () = tokio::time::sleep(refresh) => {}
        }
    }
}

/// Sends the state; `false` when the UI is gone.
async fn report(bluez: &Bluez, out: &Outbox) -> bool {
    out.send(Message::Snapshot(bluez.snapshot().await)).await
}

/// Lets a burst of changes pass, and forgets the ones that came with it.
async fn settle(changes: &mut MessageStream) {
    tokio::time::sleep(SETTLE).await;
    while changes.next().now_or_never().flatten().is_some() {}
}

async fn act(bluez: Bluez, command: Command, out: Outbox) {
    let result = bluez.run(&command).await;
    out.send(Message::Done(command, result)).await;
}

#[cfg(test)]
mod tests;
