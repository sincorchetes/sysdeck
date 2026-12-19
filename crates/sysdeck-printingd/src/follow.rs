//! How the service follows cupsd: it reads, waits for a reason to read again (the notifier, an
//! action of the user, or the clock) and reads. **What a read says is the state, what a signal
//! says is only a reason to read.** At most one read each [`Pace::gap`], and one every
//! [`Pace::busy`] while a job of the user is waiting or printing, whether or not the notifier
//! says anything: if it is silent the service still follows.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use tokio::sync::{
    Notify,
    mpsc::{UnboundedReceiver, UnboundedSender},
};

use crate::{
    cups::Cups,
    rows::{job_row, printer_detail, printer_row},
    state::{Change, Reading, State},
};

#[derive(Clone, Copy)]
pub struct Pace {
    /// The least time between two reads, however many reasons come.
    pub gap: Duration,
    /// How long to wait for a reason while a job is not final.
    pub busy: Duration,
    /// How long to wait for a reason when nothing is going on.
    pub idle: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            gap: Duration::from_secs(1),
            busy: Duration::from_secs(5),
            idle: Duration::from_secs(60),
        }
    }
}

/// One read of cupsd, or `None` if it does not answer. Only the jobs of `user` are kept, though
/// cupsd was asked for no others.
pub fn read(cups: &dyn Cups, user: &str) -> Option<Reading> {
    let printers = cups.printers().ok()?;
    let jobs = cups.jobs().ok()?;
    let default = cups.default_name();
    let is_default = |name: &str| default.as_deref() == Some(name);
    Some(Reading {
        details: printers
            .iter()
            .map(|printer| printer_detail(printer, is_default(printer.name.as_str())))
            .collect(),
        printers: printers
            .iter()
            .map(|printer| printer_row(printer, is_default(printer.name.as_str())))
            .collect(),
        jobs: jobs
            .iter()
            .filter(|job| job.owner.as_str() == user)
            .map(job_row)
            .collect(),
    })
}

/// Reads and keeps what was read, and says what changed.
pub fn refresh(cups: &dyn Cups, user: &str, state: &Mutex<State>) -> Change {
    let reading = read(cups, user);
    state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .apply(reading)
}

/// Follows cupsd for as long as the service runs; every change goes down `changes`.
pub async fn run(
    cups: Arc<dyn Cups>,
    user: String,
    state: Arc<Mutex<State>>,
    wake: Arc<Notify>,
    changes: UnboundedSender<Change>,
    pace: Pace,
) {
    loop {
        let (reading, shared, owner) = (cups.clone(), state.clone(), user.clone());
        let change =
            tokio::task::spawn_blocking(move || refresh(reading.as_ref(), &owner, &shared))
                .await
                .unwrap_or_default();
        if (change.jobs || change.printers) && changes.send(change).is_err() {
            return;
        }
        tokio::time::sleep(pace.gap).await;
        let busy = state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_busy();
        let wait = if busy { pace.busy } else { pace.idle };
        tokio::select! {
            () = wake.notified() => {}
            () = tokio::time::sleep(wait) => {}
        }
    }
}

/// Gives every change to each of `to`, for as long as one of them listens.
pub async fn fan_out(mut from: UnboundedReceiver<Change>, to: Vec<UnboundedSender<Change>>) {
    while let Some(change) = from.recv().await {
        let heard = to.iter().filter(|one| one.send(change).is_ok()).count();
        if heard == 0 {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
