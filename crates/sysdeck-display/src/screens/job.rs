//! The job of the monitors: reads them, and tries a change. A change is put back unless it is
//! kept in time, and the clock is here, so it runs whatever happens to the screen. If sysdeck
//! is closed first, the change lasts until the session ends: it was never saved.

use std::{path::PathBuf, sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task, time};

use super::{
    file,
    model::{Screen, Settings, is_the_last_one_on},
    niri::{Compositor, Niri},
};
use crate::ID;

pub const TRIAL_SECONDS: u8 = 15;
const REFRESH: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Try { name: String, settings: Settings },
    Keep,
    Undo,
    Refresh,
}

#[derive(Debug, PartialEq)]
pub enum Message {
    Screens(Vec<Screen>),
    /// A change is applied; this many seconds are left to keep it.
    Trial(u8),
    /// The trial is over: kept and saved, or put back.
    Kept,
    PutBack,
    Failed(String),
}

struct Trial {
    name: String,
    before: Settings,
    after: Settings,
    left: u8,
}

struct Worker {
    compositor: Arc<dyn Compositor>,
    saved_in: Option<PathBuf>,
    out: Outbox,
}

pub fn job(niri: Niri, commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| {
        let worker = Worker {
            compositor: Arc::new(niri),
            saved_in: file::of_user(),
            out,
        };
        worker.run(commands, Duration::from_secs(1))
    })
}

impl Worker {
    /// Runs a call to the compositor on a thread that may block.
    async fn call<T: Send + 'static>(
        &self,
        call: impl FnOnce(&dyn Compositor) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let compositor = self.compositor.clone();
        task::spawn_blocking(move || call(compositor.as_ref()))
            .await
            .map_err(|e| e.to_string())?
    }

    async fn report(&self) -> bool {
        let message = match self.call(|c| c.screens()).await {
            Ok(screens) => Message::Screens(screens),
            Err(reason) => Message::Failed(reason),
        };
        self.out.send(message).await
    }

    async fn apply(&self, name: String, settings: Settings) -> Result<(), String> {
        self.call(move |c| c.apply(&name, &settings)).await
    }

    async fn start(&self, name: String, after: Settings) -> Result<Trial, String> {
        let screens = self.call(|c| c.screens()).await?;
        let screen = screens.iter().find(|s| s.name == name);
        let before = screen.ok_or("the monitor is not there")?.now;
        if !after.on && is_the_last_one_on(&screens, &name) {
            return Err("it is the only monitor on".into());
        }
        if let Err(reason) = self.apply(name.clone(), after).await {
            // Part of it may have been taken.
            let _ = self.apply(name, before).await;
            return Err(reason);
        }
        Ok(Trial {
            name,
            before,
            after,
            left: TRIAL_SECONDS,
        })
    }

    async fn put_back(&self, trial: Trial) -> Message {
        match self.apply(trial.name, trial.before).await {
            Ok(()) => Message::PutBack,
            Err(reason) => Message::Failed(reason),
        }
    }

    fn keep(&self, trial: &Trial) -> Message {
        let Some(path) = &self.saved_in else {
            return Message::Failed("there is no home to save it in".into());
        };
        match file::save(path, &trial.name, &trial.after) {
            Ok(()) => Message::Kept,
            Err(e) => Message::Failed(e.to_string()),
        }
    }

    /// What a command or a second of the clock does to the trial; the message to send, if any.
    async fn step(&self, trial: &mut Option<Trial>, command: Option<Command>) -> Option<Message> {
        match command {
            Some(Command::Try { name, settings }) if trial.is_none() => {
                Some(match self.start(name, settings).await {
                    Ok(started) => {
                        *trial = Some(started);
                        Message::Trial(TRIAL_SECONDS)
                    }
                    Err(reason) => Message::Failed(reason),
                })
            }
            Some(Command::Keep) => trial.take().map(|t| self.keep(&t)),
            Some(Command::Undo) => match trial.take() {
                Some(t) => Some(self.put_back(t).await),
                None => None,
            },
            Some(Command::Try { .. } | Command::Refresh) => None,
            None => {
                let running = trial.as_mut()?;
                running.left = running.left.saturating_sub(1);
                if running.left > 0 {
                    return Some(Message::Trial(running.left));
                }
                let over = trial.take()?;
                Some(self.put_back(over).await)
            }
        }
    }

    async fn run(self, mut commands: mpsc::Receiver<Command>, second: Duration) {
        let mut trial = None;
        let mut reading = self.report().await;
        while reading {
            let wait = if trial.is_some() { second } else { REFRESH };
            let command = tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => Some(command),
                    None => return,
                },
                () = time::sleep(wait) => None,
            };
            let was_a_tick = command.is_none() && trial.is_some();
            if let Some(message) = self.step(&mut trial, command).await {
                let counting = matches!(message, Message::Trial(_)) && was_a_tick;
                reading = self.out.send(message).await && (counting || self.report().await);
            } else {
                reading = self.report().await;
            }
        }
    }
}

#[cfg(test)]
mod tests;
