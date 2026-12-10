//! How many conversations are served in a stretch of time. A conversation takes three attempts,
//! so without this a greeter that was taken over could connect again and again to guess.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub struct Limit {
    most: usize,
    within: Duration,
    /// When each of the last conversations was, or will be, served.
    served: VecDeque<Instant>,
}

impl Limit {
    pub fn new(most: usize, within: Duration) -> Self {
        Self {
            most,
            within,
            served: VecDeque::with_capacity(most),
        }
    }

    /// How long to wait before serving a conversation asked for at `now`, which is counted.
    pub fn admit(&mut self, now: Instant) -> Duration {
        while self
            .served
            .front()
            .is_some_and(|&then| now >= then + self.within)
        {
            self.served.pop_front();
        }
        let wait = match self.served.front() {
            Some(&oldest) if self.served.len() >= self.most => {
                self.served.pop_front();
                (oldest + self.within).saturating_duration_since(now)
            }
            _ => Duration::ZERO,
        };
        self.served.push_back(now + wait);
        wait
    }
}

#[cfg(test)]
mod tests;
