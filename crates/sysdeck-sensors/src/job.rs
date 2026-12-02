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

use sysdeck_core::fan::{
    MIN_PERCENT,
    curve::{Curve, Follower, preset},
};

use crate::{
    ID,
    control::Controls,
    model::{Kind, Snapshot},
    sysfs::Source,
};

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
    /// Make the fan follow a curve, by the name of one of the presets, as the machine's hottest
    /// temperature goes up and down.
    Curve {
        fan: String,
        preset: String,
    },
    Release {
        fan: String,
    },
    /// Limit the power of a graphics card, by its PCI address. Also a key press.
    Limit {
        card: String,
        watts: u32,
    },
    /// Give the card the default limit of its chip back.
    Unlimit {
        card: String,
    },
}

#[derive(Debug)]
pub enum Message {
    Snapshot(Snapshot),
    /// A command was done, or why not. A hold that could not be renewed comes this way too.
    Done(Result<(), String>),
    /// The fans that follow a curve, by the name of the curve: the whole truth after a change.
    Following(Vec<(String, String)>),
}

/// The job, to be started once. It ends when the panel or the UI is gone.
pub fn job(
    source: Arc<dyn Source>,
    fans: Arc<dyn Controls>,
    commands: mpsc::Receiver<Command>,
) -> Job {
    Job::new(ID, move |out| {
        run(source, fans, commands, out, EVERY, RENEW)
    })
}

/// A fan that follows a curve.
struct Following {
    name: String,
    curve: Curve,
    follower: Follower,
}

/// The highest temperature in a reading: what a curve follows, and what the service guards.
fn hottest(snapshot: &Snapshot) -> Option<f64> {
    snapshot
        .sensors
        .iter()
        .filter(|s| s.kind == Kind::Temperature && s.value.is_finite())
        .map(|s| s.value)
        .reduce(f64::max)
}

pub async fn run(
    source: Arc<dyn Source>,
    fans: Arc<dyn Controls>,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    every: Duration,
    renew: Duration,
) {
    let (mut read, mut again) = (interval(every), interval(renew));
    again.set_missed_tick_behavior(MissedTickBehavior::Delay);
    again.tick().await;
    // The fans held and at what speed, to ask for them again; and those that follow a curve.
    let mut held: HashMap<String, u8> = HashMap::new();
    let mut following: HashMap<String, Following> = HashMap::new();
    let mut hottest_now: Option<f64> = None;
    loop {
        tokio::select! {
            _ = read.tick() => {
                let reader = Arc::clone(&source);
                let Ok(snapshot) = task::spawn_blocking(move || reader.read()).await else { return };
                hottest_now = hottest(&snapshot);
                if !out.send(Message::Snapshot(snapshot)).await { return }
                let failures = follow(&fans, &mut following, &mut held, hottest_now).await;
                if !failures.is_empty() && !out.send(Message::Following(names(&following))).await { return }
                for reason in failures {
                    if !out.send(Message::Done(Err(reason))).await { return }
                }
            }
            _ = again.tick() => {
                for (fan, percent) in held.clone() {
                    if let Err(reason) = fans.set(&fan, percent, false).await {
                        held.remove(&fan);
                        following.remove(&fan);
                        if !out.send(Message::Done(Err(reason))).await { return }
                        if !out.send(Message::Following(names(&following))).await { return }
                    }
                }
            }
            command = commands.recv() => {
                let Some(command) = command else { return };
                let result = obey(&command, &fans, &mut held, &mut following, hottest_now).await;
                if !out.send(Message::Done(result)).await { return }
                if !out.send(Message::Following(names(&following))).await { return }
            }
        }
    }
}

/// Who follows which curve, in the order of the fans.
fn names(following: &HashMap<String, Following>) -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = following
        .iter()
        .map(|(fan, f)| (fan.clone(), f.name.clone()))
        .collect();
    names.sort();
    names
}

/// Does what the panel asked, from a key press (so polkit may ask for the password).
async fn obey(
    command: &Command,
    fans: &Arc<dyn Controls>,
    held: &mut HashMap<String, u8>,
    following: &mut HashMap<String, Following>,
    hottest_now: Option<f64>,
) -> Result<(), String> {
    match command {
        Command::Speed { fan, percent } => {
            following.remove(fan);
            fans.set(fan, *percent, true).await?;
            held.insert(fan.clone(), *percent);
            Ok(())
        }
        Command::Release { fan } => {
            following.remove(fan);
            held.remove(fan);
            fans.release(fan).await
        }
        Command::Limit { card, watts } => fans.limit(card, *watts).await,
        Command::Unlimit { card } => fans.unlimit(card).await,
        Command::Curve { fan, preset: name } => {
            let curve = preset(name).ok_or_else(|| format!("{name} is not a curve of sysdeck"))?;
            let now =
                hottest_now.ok_or_else(|| "no temperature is known yet to follow".to_owned())?;
            let mut follower = Follower::default();
            let percent = follower.next(&curve, now).unwrap_or(MIN_PERCENT);
            fans.set(fan, percent, true).await?;
            held.insert(fan.clone(), percent);
            following.insert(
                fan.clone(),
                Following {
                    name: name.clone(),
                    curve,
                    follower,
                },
            );
            Ok(())
        }
    }
}

/// Asks for the new speed of every fan that follows a curve, when it is worth it. A request
/// that fails ends the following of that fan. What failed is the answer.
async fn follow(
    fans: &Arc<dyn Controls>,
    following: &mut HashMap<String, Following>,
    held: &mut HashMap<String, u8>,
    hottest_now: Option<f64>,
) -> Vec<String> {
    let mut failed: Vec<(String, String)> = vec![];
    let Some(now) = hottest_now else {
        return vec![];
    };
    for (fan, state) in following.iter_mut() {
        let Some(percent) = state.follower.next(&state.curve, now) else {
            continue;
        };
        match fans.set(fan, percent, false).await {
            Ok(()) => {
                held.insert(fan.clone(), percent);
            }
            Err(reason) => failed.push((fan.clone(), reason)),
        }
    }
    for (fan, _) in &failed {
        following.remove(fan);
        held.remove(fan);
    }
    failed.into_iter().map(|(_, reason)| reason).collect()
}

#[cfg(test)]
mod tests;
