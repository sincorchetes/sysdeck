//! How long the kiosk waits for the card to come back after the console was taken: the time that
//! a suspend takes to return it, and no more.
//!
//! When the seat says `Enabled` the kiosk opens the card again. Right after a resume the driver may
//! not be ready (the device is not there yet, or says it is busy), and that is not a reason to end the login
//! screen at once; but a card that never comes is not waited for for ever either: past the limit the kiosk
//! ends with the reason, and the supervisor starts it again, which is what ends a screen that is stuck.

use std::time::{Duration, Instant};

/// What to do with a card that did not come back yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Try again at the next tick.
    Retry,
    /// It is past the limit: end.
    GiveUp,
}

pub struct Comeback {
    limit: Duration,
    /// When the first failure of this wait was, if there is a wait.
    since: Option<Instant>,
}

impl Comeback {
    pub fn new(limit: Duration) -> Self {
        Self { limit, since: None }
    }

    /// Whether the card is being waited for.
    pub fn waiting(&self) -> bool {
        self.since.is_some()
    }

    /// The card did not come back at `now`. The first failure starts the wait, and a failure that is
    /// `limit` or more after that one ends it.
    pub fn failed(&mut self, now: Instant) -> Verdict {
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since) >= self.limit {
            Verdict::GiveUp
        } else {
            Verdict::Retry
        }
    }

    /// The card is back, or the console went again: there is nothing to wait for.
    pub fn done(&mut self) {
        self.since = None;
    }
}

#[cfg(test)]
mod tests;
