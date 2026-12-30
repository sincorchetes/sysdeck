//! A while with no question after one that was not a yes (finding A-45 of the audit of
//! 2026-12-29): any program of the user can write a request, and without it the box came up
//! again as soon as the user said no, or as soon as it went by itself, until a key meant for
//! another window said yes.

use std::time::{Duration, Instant};

/// How long no question is asked after one that was not a yes.
pub const QUIET: Duration = Duration::from_secs(30);

/// Until when no question is asked.
#[derive(Default)]
pub struct Quiet(Option<Instant>);

impl Quiet {
    /// No question for `QUIET` from `now`.
    pub fn from(&mut self, now: Instant) {
        self.0 = now.checked_add(QUIET);
    }

    /// Whether a question may not be asked at `now`.
    pub fn holds(&self, now: Instant) -> bool {
        self.0.is_some_and(|until| now < until)
    }

    /// The while is over: for the tests that ask again at once.
    #[cfg(test)]
    pub fn end(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_a_no_nothing_is_asked_for_a_while() {
        let mut quiet = Quiet::default();
        let now = Instant::now();
        assert!(!quiet.holds(now));
        quiet.from(now);
        assert!(quiet.holds(now));
        assert!(quiet.holds(now + QUIET - Duration::from_millis(1)));
        assert!(!quiet.holds(now + QUIET));
        quiet.end();
        assert!(!quiet.holds(now));
    }
}
