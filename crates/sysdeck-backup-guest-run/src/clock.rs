//! Time, as a thing that can be given: the deadlines of a pass (15 s to freeze, 30 s before the
//! watchdog thaws) are tried without waiting for them.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub trait Clock {
    /// Milliseconds on a clock that only goes forward, from a point that nobody sees.
    fn now_ms(&self) -> u64;
    /// Unix seconds, for what is written in the record.
    fn unix(&self) -> u64;
    fn sleep_ms(&self, ms: u64);
}

/// The real one.
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn unix(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }

    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// A clock that moves only when it is told to, or when something sleeps on it: **sleeping is
/// advancing**, so what waits for a second takes no time.
#[derive(Debug, Default)]
pub struct FakeClock {
    ms: AtomicU64,
    unix_at_start: u64,
}

impl FakeClock {
    pub fn new(unix_at_start: u64) -> Self {
        Self {
            ms: AtomicU64::new(0),
            unix_at_start,
        }
    }

    pub fn advance(&self, ms: u64) {
        self.ms.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.ms.load(Ordering::SeqCst)
    }

    fn unix(&self) -> u64 {
        self.unix_at_start.saturating_add(self.now_ms() / 1000)
    }

    fn sleep_ms(&self, ms: u64) {
        self.advance(ms);
    }
}

#[cfg(test)]
mod tests;
