//! The job that keeps the panel up to date and does what it is asked.
//!
//! One job owns the connection to the bus for as long as the panel lives. Commands run on
//! their own tasks, as a polkit question can take a while to answer.

use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use sysdeck_core::user_profile::UserProfile;
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use zbus::Connection;

use crate::{
    ID,
    auto::{self, Auto},
    logind_form::System,
    model::Snapshot,
    power::{Changes, Command, Failure, Power},
    profiles,
    session_form::{self, Session},
};

/// How often the state is read even when nothing was announced, in case a signal was
/// missed or a service restarted.
pub const REFRESH: Duration = Duration::from_secs(15);
/// How long to wait after a change before reading, so that a burst of signals (a battery
/// that reports every percent) costs one reading.
pub const SETTLE: Duration = Duration::from_millis(500);
/// How long after a command that changes the kernel or a unit the state is read again: the time
/// for a scheduler that was restarted to be back.
pub const AFTER_COMMAND: Duration = Duration::from_secs(1);

/// What the job tells the panel.
#[derive(Debug)]
// A reading is sent once in a while and moved once: boxing it would only add noise.
#[allow(clippy::large_enum_variant)]
pub enum Message {
    Snapshot(Result<Snapshot, Failure>),
    /// A command finished: `Ok`, or the reason it did not work.
    Done(Result<(), String>),
    /// Whether automatic power management is on, as saved.
    Auto(bool),
    /// The power profiles of the user's, as saved.
    Profiles(Vec<UserProfile>),
    /// What the form for the lid and idleness needs, asked for with a key.
    Session(Session),
    Logind(System),
}

/// The job, to be started once. It does what comes in `commands`, and ends when the panel
/// (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match Connection::system().await {
            Ok(connection) => {
                let on = tokio::task::spawn_blocking(auto::saved)
                    .await
                    .unwrap_or(true);
                out.send(Message::Auto(on)).await;
                let mine = tokio::task::spawn_blocking(profiles::saved)
                    .await
                    .unwrap_or_default();
                out.send(Message::Profiles(mine)).await;
                let power = Power::new(connection);
                watch(power, commands, out, REFRESH, Auto::new(on)).await;
            }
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
    mut auto: Auto,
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
    // What a command did to the kernel or to systemd is not announced by a signal: a command that
    // says so is followed by a reading once it is done, after a moment for the change to settle.
    let (done, mut finished) = mpsc::channel::<()>(8);
    loop {
        if reload {
            let snapshot = power.snapshot().await;
            // The supply changed: follow it, quietly (a poll never prompts).
            let wanted = snapshot.as_ref().ok().and_then(|s| auto.consider(s));
            if let Some(profile) = wanted {
                let command = Command::ApplyAuto(profile);
                tokio::spawn(act(power.clone(), command, out.clone(), Some(done.clone())));
            }
            if !out.send(Message::Snapshot(snapshot)).await {
                return;
            }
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
                if let Command::SetAuto(on) = command {
                    auto.on = on;
                }
                let asked_to_read = command == Command::Refresh;
                let follow_up = command.rereads().then(|| done.clone());
                tokio::spawn(act(power.clone(), command, out.clone(), follow_up));
                // The daemon announces what a change did: no reading of its own, unless
                // the user asked for one.
                reload = asked_to_read;
            }
            Some(()) = finished.recv() => {
                tokio::time::sleep(AFTER_COMMAND).await;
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

async fn act(power: Power, command: Command, out: Outbox, follow_up: Option<mpsc::Sender<()>>) {
    let result = power.run(&command).await;
    if matches!(command, Command::ReadSession | Command::ReadLogind) {
        let session = session_form::load(power.connection(), power.sys()).await;
        let message = if command == Command::ReadSession {
            Message::Session(session)
        } else {
            Message::Logind(System::of(session).await)
        };
        out.send(message).await;
    }
    let ok = result.is_ok();
    out.send(Message::Done(result)).await;
    if ok && command.changes_profiles() {
        let mine = tokio::task::spawn_blocking(profiles::saved)
            .await
            .unwrap_or_default();
        out.send(Message::Profiles(mine)).await;
    }
    if let (true, Some(done)) = (ok, follow_up) {
        let _ = done.send(()).await;
    }
}

#[cfg(test)]
mod tests;
