//! The job that keeps the panel up to date and does what it is asked.
//!
//! One job owns the connection to the bus for as long as the panel lives. Commands run on
//! their own tasks, as a polkit question can take a while to answer.

use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use zbus::Connection;

use crate::{
    ID,
    model::Snapshot,
    power::{Changes, Command, Failure, Power},
};

/// How often the state is read even when nothing was announced, in case a signal was
/// missed or a service restarted.
pub const REFRESH: Duration = Duration::from_secs(15);
/// How long to wait after a change before reading, so that a burst of signals (a battery
/// that reports every percent) costs one reading.
pub const SETTLE: Duration = Duration::from_millis(500);

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Failure>),
    /// A command finished: `Ok`, or the reason it did not work.
    Done(Result<(), String>),
}

/// The job, to be started once. It does what comes in `commands`, and ends when the panel
/// (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match Connection::system().await {
            Ok(connection) => watch(Power::new(connection), commands, out, REFRESH).await,
            Err(e) => {
                out.send(Message::Snapshot(Err(Failure::Other(e.to_string()))))
                    .await;
            }
        }
    })
}

/// Reports the state now, again after each change that is announced and every `refresh`,
/// and carries out the commands as they come.
pub async fn watch(
    power: Power,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    refresh: Duration,
) {
    // Subscribe before the first reading so that no change falls between the two.
    let mut changes = match power.changes().await {
        Ok(changes) => changes,
        Err(e) => {
            out.send(Message::Snapshot(Err(Failure::Other(e.to_string()))))
                .await;
            return;
        }
    };
    let mut reload = true;
    loop {
        if reload && !out.send(Message::Snapshot(power.snapshot().await)).await {
            return;
        }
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
                let refresh_only = command == Command::Refresh;
                tokio::spawn(act(power.clone(), command, out.clone()));
                // The daemon announces what a change did: no reading of its own, unless
                // the user asked for one.
                reload = refresh_only;
            }
            () = tokio::time::sleep(refresh) => {}
        }
    }
}

/// Lets a burst of changes pass, and forgets the ones that came with it.
async fn settle(changes: &mut Changes) {
    tokio::time::sleep(SETTLE).await;
    while changes.next().now_or_never().flatten().is_some() {}
}

async fn act(power: Power, command: Command, out: Outbox) {
    out.send(Message::Done(power.run(&command).await)).await;
}

#[cfg(test)]
mod tests;
