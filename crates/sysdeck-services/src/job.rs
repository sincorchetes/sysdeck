//! The job that reads the services every few seconds and does what the panel asks, from a key
//! press (so polkit may ask for a password).

use std::{sync::Arc, time::Duration};

use sysdeck_core::{dbus::UnitAction, units::Enablement};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{ID, bus::Systemd, model::Snapshot};

/// How often the services are read.
pub const EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Control { unit: String, action: UnitAction },
    Enablement { unit: String, change: Enablement },
}

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, String>),
    /// A command was done, or why not.
    Done(Result<(), String>),
}

/// The job, to be started once. It ends when the panel or the UI is gone.
pub fn job(systemd: Arc<dyn Systemd>, commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| run(systemd, commands, out, EVERY))
}

pub async fn run(
    systemd: Arc<dyn Systemd>,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    every: Duration,
) {
    let mut tick = tokio::time::interval(every);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if !out.send(Message::Snapshot(systemd.read().await)).await { return }
            }
            command = commands.recv() => {
                let Some(command) = command else { return };
                let result = match &command {
                    Command::Control { unit, action } => systemd.control(unit, *action).await,
                    Command::Enablement { unit, change } => systemd.enablement(unit, *change).await,
                };
                if !out.send(Message::Done(result)).await { return }
                // What changed is read at once instead of waiting for the next turn.
                if !out.send(Message::Snapshot(systemd.read().await)).await { return }
            }
        }
    }
}

#[cfg(test)]
mod tests;

/// The fake systemd of the job's tests, for the panel's too.
#[cfg(test)]
pub(crate) mod tests_support {
    pub use super::tests::Fake;
}
