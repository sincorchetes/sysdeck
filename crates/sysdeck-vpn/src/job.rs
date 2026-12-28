//! The job that keeps the panel up to date and does what it is asked.
//!
//! One job owns the connection to the bus for as long as the panel lives. Commands run on
//! their own tasks, as a request can take seconds.

use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use sysdeck_core::{
    netconf::IpConfig, secrets::Question, vpn_options::Options, vpn_plugins::Plugin,
};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use zbus::{Connection, MessageStream};

use crate::{
    ID,
    model::Snapshot,
    nm::{Command, Failure, NetworkManager, Reply, Report},
};

/// How often the state is read even when NetworkManager has said nothing, in case it
/// missed a change or restarted.
pub const REFRESH: Duration = Duration::from_secs(15);
/// How long to wait after a change before reading, so that the burst of signals that a
/// scan makes (every access point reports its signal strength) costs one reading.
pub const SETTLE: Duration = Duration::from_millis(500);
/// Questions waiting for the panel; NetworkManager asks one at a time per connection, so
/// more than this is a sign that something is wrong.
const QUEUED_QUESTIONS: usize = 4;

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Failure>),
    /// A command finished: `Ok`, or the reason it did not work.
    Done(Result<(), String>),
    /// The IPv4 settings of a profile, read to be edited, or why they could not be read.
    Loaded(Result<Box<IpConfig>, String>),
    /// The options of the plugin of a profile, read to be edited, or why they could not be.
    Options(Result<Options, String>),
    /// NetworkManager needs a password the user has to give.
    Ask(Question),
    /// The result of making a VPN out of a file.
    Imported(Result<Report, String>),
    /// The VPN plugins that are installed.
    Plugins(Vec<Plugin>),
    /// The result of adding an empty VPN of a plugin.
    Created(Result<Report, String>),
}

/// The job, to be started once. It does what comes in `commands`, and ends when the
/// panel (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match sysdeck_serving::system().await {
            Ok(connection) => {
                // The keyring is on the bus of the session; without it a VPN asks for its
                // password each time, as it did.
                let session = Connection::session().await.ok();
                let nm = NetworkManager::new(connection).with_session(session);
                watch(nm, commands, out, REFRESH).await;
            }
            Err(e) => {
                let failure = Failure::Other(e.to_string());
                out.send(Message::Snapshot(Err(failure))).await;
            }
        }
    })
}

/// Reports the state now, again after each change NetworkManager announces and every
/// `refresh`, and carries out the commands as they come.
pub async fn watch(
    nm: NetworkManager,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    refresh: Duration,
) {
    // Answering for NetworkManager is best effort: without it, a VPN that asks for a
    // password fails to connect, and everything else works.
    forward_questions(&nm, out.clone()).await;
    // Subscribe before the first reading so that no change falls between the two.
    let mut changes = match nm.changes().await {
        Ok(changes) => changes,
        Err(e) => {
            let failure = Failure::Other(e.to_string());
            out.send(Message::Snapshot(Err(failure))).await;
            return;
        }
    };
    let mut reload = true;
    loop {
        if reload && !out.send(Message::Snapshot(nm.snapshot().await)).await {
            return;
        }
        // A command changes the state, which NetworkManager announces: no reading of its own.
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
                tokio::spawn(act(nm.clone(), command, out.clone()));
                reload = false;
            }
            () = out.rest(refresh) => {}
        }
    }
}

/// Serves the secret agent and sends each of its questions to the panel, which shows them.
async fn forward_questions(nm: &NetworkManager, out: Outbox) {
    let (questions, mut received) = mpsc::channel(QUEUED_QUESTIONS);
    // Registering can fail (NetworkManager is not there yet); the questions would never come.
    if nm.serve_agent(questions).await.is_err() {
        return;
    }
    tokio::spawn(async move {
        while let Some(question) = received.recv().await {
            if !out.send(Message::Ask(question)).await {
                return;
            }
        }
    });
}

/// Lets a burst of changes pass, and forgets the ones that came with it.
async fn settle(changes: &mut MessageStream) {
    tokio::time::sleep(SETTLE).await;
    while changes.next().now_or_never().flatten().is_some() {}
}

async fn act(nm: NetworkManager, command: Command, out: Outbox) {
    let ran = {
        let (nm, command) = (nm.clone(), command.clone());
        guard::within(guard::LIMIT, async move { nm.run(&command).await }).await
    };
    let message = match (ran, command) {
        (Ok(Reply::Loaded(settings)), _) => Message::Loaded(Ok(settings)),
        (Err(reason), Command::Load { .. }) => Message::Loaded(Err(reason)),
        (Ok(Reply::Options(options)), _) => Message::Options(Ok(options)),
        (Err(reason), Command::LoadOptions { .. }) => Message::Options(Err(reason)),
        (Ok(Reply::Imported(report)), _) => Message::Imported(Ok(report)),
        (Err(reason), Command::Import { .. } | Command::CreateWireGuard { .. }) => {
            Message::Imported(Err(reason))
        }
        (Ok(Reply::Plugins(plugins)), _) => Message::Plugins(plugins),
        (Ok(Reply::Created(report)), _) => Message::Created(Ok(report)),
        (Err(reason), Command::Create { .. }) => Message::Created(Err(reason)),
        (result, _) => Message::Done(result.map(|_| ())),
    };
    out.send(message).await;
}

mod guard;
#[cfg(test)]
mod tests;
