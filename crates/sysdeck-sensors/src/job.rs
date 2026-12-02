//! The job that reads the sensors once a second, and holds the fans the user chose.
//!
//! Reading is a few hundred small files, so it runs on a blocking task and never on the thread
//! that draws. A fan held by hand is a lease that ends after 90 seconds, so the job asks again
//! while the panel lives: close sysdeck and the fans go back to the chip by themselves.

use std::{collections::HashMap, sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{
    sync::mpsc,
    task,
    time::{MissedTickBehavior, interval},
};

use crate::{ID, control::FanControl, model::Snapshot, sysfs::Source};

/// How often the sensors are read.
pub const EVERY: Duration = Duration::from_secs(1);
/// How often a held fan is asked for again: well inside the lease of 90 seconds.
pub const RENEW: Duration = Duration::from_secs(30);

/// What the panel asks of the fans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Hold the fan at a speed. It is a key press, so polkit may ask for the password.
    Speed {
        fan: String,
        percent: u8,
    },
    Release {
        fan: String,
    },
}

#[derive(Debug)]
pub enum Message {
    Snapshot(Snapshot),
    /// A command was done, or why not. A hold that could not be renewed comes this way too.
    Done(Result<(), String>),
}

/// The job, to be started once. It ends when the panel or the UI is gone.
pub fn job(
    source: Arc<dyn Source>,
    fans: Arc<dyn FanControl>,
    commands: mpsc::Receiver<Command>,
) -> Job {
    Job::new(ID, move |out| {
        run(source, fans, commands, out, EVERY, RENEW)
    })
}

pub async fn run(
    source: Arc<dyn Source>,
    fans: Arc<dyn FanControl>,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    every: Duration,
    renew: Duration,
) {
    let (mut read, mut again) = (interval(every), interval(renew));
    again.set_missed_tick_behavior(MissedTickBehavior::Delay);
    again.tick().await;
    // The fans held and at what speed, to ask for them again.
    let mut held: HashMap<String, u8> = HashMap::new();
    loop {
        tokio::select! {
            _ = read.tick() => {
                let reader = Arc::clone(&source);
                let Ok(snapshot) = task::spawn_blocking(move || reader.read()).await else { return };
                if !out.send(Message::Snapshot(snapshot)).await { return }
            }
            _ = again.tick() => {
                for (fan, percent) in held.clone() {
                    if let Err(reason) = fans.set(&fan, percent, false).await {
                        held.remove(&fan);
                        if !out.send(Message::Done(Err(reason))).await { return }
                    }
                }
            }
            command = commands.recv() => {
                let Some(command) = command else { return };
                let result = match &command {
                    Command::Speed { fan, percent } => fans.set(fan, *percent, true).await,
                    Command::Release { fan } => fans.release(fan).await,
                };
                match (&command, &result) {
                    (Command::Speed { fan, percent }, Ok(())) => { held.insert(fan.clone(), *percent); }
                    (Command::Release { fan }, _) => { held.remove(fan); }
                    _ => {}
                }
                if !out.send(Message::Done(result)).await { return }
            }
        }
    }
}

#[cfg(test)]
mod tests;
