//! The job that reads the services every few seconds and does what the panel asks, from a key
//! press (so polkit may ask for a password).

use std::{sync::Arc, time::Duration};

use sysdeck_core::{dbus::UnitAction, security::Report, unit_file::NewUnit, units::Enablement};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    bus::Systemd,
    model::{Analysis, Snapshot},
};

/// How often the services are read.
pub const EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Control {
        unit: String,
        action: UnitAction,
        user: bool,
    },
    Enablement {
        unit: String,
        change: Enablement,
        user: bool,
    },
    /// Make a unit file for the user's manager; `start` also enables it and starts it.
    Create { unit: NewUnit, start: bool },
    /// Work out why the boot of a manager took what it took; it changes nothing.
    Analyze { user: bool },
    /// Score how exposed the services of a manager are; it changes nothing.
    Audit { user: bool },
}

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, String>),
    /// A command was done (and where a file was made, if one was), or why not.
    Done(Result<Option<String>, String>),
    /// Whose boot, and why it took what it took.
    Analysis(bool, Result<Analysis, String>),
    /// Whose services, and how exposed each is.
    Audit(bool, Result<Vec<Report>, String>),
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
                if let Some(answer) = read_only(systemd.as_ref(), &command).await {
                    if !out.send(answer).await { return }
                    continue;
                }
                let result = obey(systemd.as_ref(), &command).await;
                if !out.send(Message::Done(result)).await { return }
                // What changed is read at once instead of waiting for the next turn.
                if !out.send(Message::Snapshot(systemd.read().await)).await { return }
            }
        }
    }
}

/// Answers the commands that only read, or `None` for one that changes something.
async fn read_only(systemd: &dyn Systemd, command: &Command) -> Option<Message> {
    match command {
        Command::Analyze { user } => Some(Message::Analysis(*user, systemd.analyze(*user).await)),
        Command::Audit { user } => Some(Message::Audit(*user, systemd.audit(*user).await)),
        _ => None,
    }
}

async fn obey(systemd: &dyn Systemd, command: &Command) -> Result<Option<String>, String> {
    match command {
        Command::Control { unit, action, user } => {
            systemd.control(unit, *action, *user).await.map(|()| None)
        }
        Command::Enablement { unit, change, user } => systemd
            .enablement(unit, *change, *user)
            .await
            .map(|()| None),
        Command::Create { unit, start } => systemd.create(unit.clone(), *start).await.map(Some),
        // Answered by the job before it gets here: they only read.
        Command::Analyze { .. } | Command::Audit { .. } => Ok(None),
    }
}

#[cfg(test)]
mod tests;

/// The fake systemd of the job's tests, for the panel's too.
#[cfg(test)]
pub(crate) mod tests_support {
    pub use super::tests::Fake;
}
