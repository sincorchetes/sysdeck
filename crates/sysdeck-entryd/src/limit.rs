//! How soon the next conversation is served. Two things hold it back, and neither locks anybody
//! out.
//!
//! **How many in a stretch of time.** A conversation takes three attempts, so without this a
//! greeter that was taken over could connect again and again to guess.
//!
//! **How the last ones ended.** Conversations that end with nobody logged in, one after the
//! other, make the next one wait: nothing for the first two (six wrong passwords are what a
//! person does), then five seconds, and twice as long each time up to a minute, counted from when
//! the last one ended. A quarter of an hour with none forgets them; **a login that works does
//! not** (finding A-37 of the audit of 2026-12-29): the count is of the screen and not of an
//! account, so a person with an account of their own could spend their attempts on another one
//! and wipe the wait by logging in themselves. Guessing at the screen goes from some thirty
//! attempts a minute to fewer than three; the
//! person who comes after waits a minute at most, once, and is never refused. There is no lock of
//! an account here: that is a policy of the system (`pam_faillock`, where the distribution has
//! it), with the costs that `docs/design/login-audit.md` writes down (M-3).

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Conversations that may end with nobody logged in before the next one waits.
const FREE: u32 = 2;
const FIRST_WAIT: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// How long after the last of them the ones that ended with nobody are forgotten.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(15 * 60);

/// How a conversation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Somebody logged in (and their session is over by now).
    LoggedIn,
    /// Somebody logged in, the greeter was told to leave, and then their session could not be
    /// started or closed. The password was right, so it is no guess and makes nobody wait.
    LoggedInThenFailed,
    /// Nobody did: wrong passwords, a greeter that left, a worker that failed.
    Nobody,
}

pub struct Limit {
    most: usize,
    within: Duration,
    /// When each of the last conversations was, or will be, served.
    served: VecDeque<Instant>,
    /// How many ended with nobody logged in since the last login, and when the last of them did.
    nobody: u32,
    last_nobody: Option<Instant>,
}

impl Limit {
    pub fn new(most: usize, within: Duration) -> Self {
        Self {
            most,
            within,
            served: VecDeque::with_capacity(most),
            nobody: 0,
            last_nobody: None,
        }
    }

    /// How long to wait before serving a conversation asked for at `now`, which is counted.
    pub fn admit(&mut self, now: Instant) -> Duration {
        while self
            .served
            .front()
            .is_some_and(|&then| is_past(then, self.within, now))
        {
            self.served.pop_front();
        }
        let crowded = match self.served.front() {
            Some(&oldest) if self.served.len() >= self.most => {
                self.served.pop_front();
                left_of(oldest, self.within, now)
            }
            _ => Duration::ZERO,
        };
        let wait = crowded.max(self.slowed(now));
        self.served.push_back(now.checked_add(wait).unwrap_or(now));
        wait
    }

    /// Writes down how the conversation that was served ended, at `now`. A login changes
    /// nothing of what the ones before it earned.
    pub fn ended(&mut self, now: Instant, how: Ended) {
        if how == Ended::Nobody {
            self.nobody = self.remembered(now).saturating_add(1);
            self.last_nobody = Some(now);
        }
    }

    /// How many ended with nobody logged in, of the ones that still count at `now`.
    fn remembered(&self, now: Instant) -> u32 {
        match self.last_nobody {
            Some(then) if !is_past(then, FORGOTTEN_AFTER, now) => self.nobody,
            _ => 0,
        }
    }

    /// What is left at `now` of the wait that the last conversations earned.
    fn slowed(&self, now: Instant) -> Duration {
        let (Some(then), over) = (self.last_nobody, self.remembered(now).saturating_sub(FREE))
        else {
            return Duration::ZERO;
        };
        if over == 0 {
            return Duration::ZERO;
        }
        // Past a few doublings it is the longest wait anyway.
        let wait = FIRST_WAIT
            .saturating_mul(2_u32.saturating_pow(over.saturating_sub(1).min(8)))
            .min(LONGEST_WAIT);
        left_of(then, wait, now)
    }
}

/// Whether `long` after `then` is `now` or before it. A time that cannot be told (it would be
/// past what the clock counts) has not come.
fn is_past(then: Instant, long: Duration, now: Instant) -> bool {
    then.checked_add(long).is_some_and(|end| now >= end)
}

/// What is left at `now` of a wait of `long` that began at `then`.
fn left_of(then: Instant, long: Duration, now: Instant) -> Duration {
    then.checked_add(long)
        .map_or(long, |end| end.saturating_duration_since(now))
}

#[cfg(test)]
mod tests;
