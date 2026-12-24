//! When a monitor is drawn again after a draw failed. The frame is not drawn until something
//! changes, and a draw that failed left nothing queued and told no program to draw, so with no
//! other event the screen stayed as it was for good.

use std::time::Duration;

/// The wait before the first new try; each one after waits twice as long.
const FIRST: Duration = Duration::from_millis(16);
/// The longest wait between two tries.
const LONGEST: Duration = Duration::from_secs(1);
/// How many tries in a row are made by the clock. Past them a card that keeps refusing is left
/// alone until something changes, so the failure does not turn into a loop that takes the processor.
const TRIES: u32 = 8;

#[derive(Default)]
pub struct Retry {
    failures: u32,
}

impl Retry {
    /// A draw failed: how long to wait to try again, or `None` once it failed `TRIES` times in a
    /// row.
    pub fn failed(&mut self) -> Option<Duration> {
        self.failures = self.failures.saturating_add(1);
        if self.failures > TRIES {
            return None;
        }
        let doublings = self.failures.saturating_sub(1);
        let wait = FIRST.saturating_mul(1_u32.checked_shl(doublings).unwrap_or(u32::MAX));
        Some(wait.min(LONGEST))
    }

    /// A draw went through: the next failure begins again.
    pub fn drawn(&mut self) {
        self.failures = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waits(retry: &mut Retry, count: u32) -> Vec<Option<u64>> {
        (0..count)
            .map(|_| retry.failed().map(|wait| wait.as_millis() as u64))
            .collect()
    }

    #[test]
    fn each_try_waits_twice_as_long_as_the_one_before_up_to_the_longest() {
        let mut retry = Retry::default();
        assert_eq!(
            waits(&mut retry, TRIES),
            [16, 32, 64, 128, 256, 512, 1000, 1000].map(Some)
        );
    }

    #[test]
    fn after_the_tries_it_is_left_alone_however_many_failures_come() {
        let mut retry = Retry::default();
        waits(&mut retry, TRIES);
        assert_eq!(waits(&mut retry, 100), vec![None; 100]);
    }

    #[test]
    fn a_draw_that_goes_through_makes_the_next_failure_begin_again() {
        let mut retry = Retry::default();
        waits(&mut retry, 3);
        retry.drawn();
        assert_eq!(waits(&mut retry, 2), [Some(16), Some(32)]);
        waits(&mut retry, 100);
        retry.drawn();
        assert_eq!(retry.failed(), Some(FIRST));
    }

    #[test]
    fn a_count_that_cannot_grow_any_more_does_not_overflow() {
        let mut retry = Retry { failures: u32::MAX };
        assert_eq!(retry.failed(), None);
        assert_eq!(retry.failed(), None);
    }
}
