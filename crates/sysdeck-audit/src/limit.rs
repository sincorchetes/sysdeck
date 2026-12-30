//! How many refused requests of one user are written down (finding A-16 of the audit of
//! 2026-12-29).
//!
//! Any user may call a service, and a request that is refused is written too: a user who calls
//! in a loop would write thousands of lines a second, past the rate that journald takes for a
//! unit, and journald would then drop the lines of the real requests as well. So the refusals of
//! one user are written up to a few in a while, and the rest are counted and told in one line
//! when the next while begins. A request that was done is always written: it is what a user
//! cannot do in a loop, since polkit asks for it.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// The refusals of one user written in one while.
pub const BURST: usize = 20;
/// How long a while is.
pub const WHILE: Duration = Duration::from_secs(60);
/// The most users followed at once; past it, a new one is counted with those the bus could not
/// name (one entry more), so that the map is bounded however many users there are.
const MOST_CALLERS: usize = 256;

/// What to do with a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Write it; before it, say that this many of the last while were not written, if any.
    Write { skipped: usize },
    /// Count it, and write nothing.
    Skip,
}

struct Count {
    since: Instant,
    written: usize,
    skipped: usize,
}

/// The refusals of each user in the current while.
#[derive(Default)]
pub struct Limiter(HashMap<Option<u32>, Count>);

impl Limiter {
    /// The verdict on one more refusal of `uid` at `now`.
    pub fn refusal(&mut self, uid: Option<u32>, now: Instant) -> Verdict {
        if self.0.len() >= MOST_CALLERS {
            self.forget_the_quiet(now);
        }
        let full = self.0.len() >= MOST_CALLERS && !self.0.contains_key(&uid);
        let key = if full { None } else { uid };
        let count = self.0.entry(key).or_insert(Count {
            since: now,
            written: 0,
            skipped: 0,
        });
        let mut skipped = 0;
        if now.saturating_duration_since(count.since) >= WHILE {
            skipped = count.skipped;
            *count = Count {
                since: now,
                written: 0,
                skipped: 0,
            };
        }
        if count.written >= BURST {
            count.skipped = count.skipped.saturating_add(1);
            return Verdict::Skip;
        }
        count.written = count.written.saturating_add(1);
        Verdict::Write { skipped }
    }

    /// Forgets the users whose while is over and who have nothing left to tell, so that once the
    /// map is full a new user is not counted with the unknown for as long as the service runs. A
    /// user whose refusals were left out keeps the place, so that their count is still told.
    fn forget_the_quiet(&mut self, now: Instant) {
        self.0.retain(|_, count| {
            count.skipped > 0 || now.saturating_duration_since(count.since) < WHILE
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_has_a_burst_of_refusals_written_and_the_rest_counted() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for _ in 0..BURST {
            assert_eq!(
                limiter.refusal(Some(1000), start),
                Verdict::Write { skipped: 0 }
            );
        }
        for _ in 0..5 {
            assert_eq!(limiter.refusal(Some(1000), start), Verdict::Skip);
        }
        // Another user has a burst of their own.
        assert_eq!(
            limiter.refusal(Some(1001), start),
            Verdict::Write { skipped: 0 }
        );
        // A moment before the while ends, still nothing.
        let almost = start + WHILE - Duration::from_millis(1);
        assert_eq!(limiter.refusal(Some(1000), almost), Verdict::Skip);
        // The next while begins by telling how many were left out.
        let next = start + WHILE;
        assert_eq!(
            limiter.refusal(Some(1000), next),
            Verdict::Write { skipped: 6 }
        );
        assert_eq!(
            limiter.refusal(Some(1000), next),
            Verdict::Write { skipped: 0 }
        );
    }

    #[test]
    fn past_the_most_users_a_new_one_shares_the_count_of_the_unknown() {
        let mut limiter = Limiter::default();
        let now = Instant::now();
        for uid in 0..MOST_CALLERS as u32 {
            limiter.refusal(Some(uid), now);
        }
        assert!(limiter.0.len() <= MOST_CALLERS + 1);
        for _ in 0..BURST {
            assert_eq!(
                limiter.refusal(Some(99_999), now),
                Verdict::Write { skipped: 0 }
            );
        }
        assert_eq!(limiter.refusal(None, now), Verdict::Skip, "the same count");
        assert!(limiter.0.len() <= MOST_CALLERS + 1);
        // One that is followed keeps its own.
        assert_eq!(limiter.refusal(Some(3), now), Verdict::Write { skipped: 0 });
    }

    #[test]
    fn once_their_while_is_over_the_quiet_users_make_room_for_a_new_one() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for uid in 0..MOST_CALLERS as u32 {
            limiter.refusal(Some(uid), start);
        }
        // User 0 had refusals left out: their count is still to be told.
        for _ in 0..BURST {
            limiter.refusal(Some(0), start);
        }
        let almost = start + WHILE - Duration::from_millis(1);
        limiter.refusal(Some(99_999), almost);
        assert!(
            !limiter.0.contains_key(&Some(99_999)),
            "not before the while is over"
        );

        let later = start + WHILE;
        assert_eq!(
            limiter.refusal(Some(99_998), later),
            Verdict::Write { skipped: 0 }
        );
        assert!(limiter.0.contains_key(&Some(99_998)), "a place of its own");
        assert_eq!(limiter.0.len(), 3, "the unknown, user 0 and the new one");
        assert_eq!(
            limiter.refusal(Some(0), later),
            Verdict::Write { skipped: 1 },
            "what was left out of user 0 is told"
        );
    }
}
