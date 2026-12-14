//! A compositor that hangs leaves a frozen screen that no key gets out of: it is the one that
//! switches the console, so not even that works. The main loop says it is alive at each turn and
//! every few seconds even when nothing happens; a thread of its own looks, and if it has said
//! nothing for too long it ends the process, so that the session ends and the login screen
//! comes back, as it would for a crash (and not with a screen that was locked left open).
//!
//! `SYSDECK_WM_WATCHDOG` is the seconds it waits (at least 5), or `0` or `off` to turn it off,
//! for stopping the compositor in a debugger.

use std::env;
use std::ffi::OsStr;
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// How often the main loop says it is alive when nothing wakes it.
pub const BEAT_EVERY: Duration = Duration::from_secs(5);
/// How long it may say nothing before it is taken as hung when nothing is chosen. A stall of the
/// card of a few seconds is not one.
pub const HANG_AFTER: Duration = Duration::from_secs(30);
/// The least that may be chosen: shorter than a few beats would end a compositor that is well.
const LEAST: Duration = Duration::from_secs(5);

/// When the main loop last said it was alive, as milliseconds since the compositor started.
#[derive(Clone)]
pub struct Heartbeat {
    started: Instant,
    last: Arc<AtomicU64>,
}

impl Heartbeat {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            last: Arc::new(AtomicU64::new(0)),
        }
    }

    /// The main loop is alive.
    pub fn beat(&self) {
        self.last.store(self.elapsed_ms(), Ordering::Relaxed);
    }

    /// How long since the last beat.
    pub fn silent_for(&self) -> Duration {
        let last = self.last.load(Ordering::Relaxed);
        Duration::from_millis(self.elapsed_ms().saturating_sub(last))
    }

    fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// How long to wait for the main loop, from what `SYSDECK_WM_WATCHDOG` says. `None`: not at all.
pub fn limit_from(wanted: Option<&OsStr>) -> Option<Duration> {
    let Some(text) = wanted.and_then(OsStr::to_str) else {
        return Some(HANG_AFTER);
    };
    match text.trim() {
        "0" | "off" => None,
        seconds => Some(seconds.parse().map_or(HANG_AFTER, |seconds| {
            Duration::from_secs(seconds).max(LEAST)
        })),
    }
}

/// Looks every `check_every` and calls `on_hang` once if the loop said nothing for `limit`.
pub fn watch(
    heartbeat: Heartbeat,
    limit: Duration,
    check_every: Duration,
    on_hang: impl FnOnce(Duration) + Send + 'static,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        loop {
            thread::sleep(check_every);
            let quiet = heartbeat.silent_for();
            if quiet >= limit {
                return on_hang(quiet);
            }
        }
    })
}

/// What is done for a hang: say so, and end with a core file for whoever looks at it.
fn end_the_session(quiet: Duration) {
    eprintln!(
        "sysdeck-wm: the compositor did not answer for {} s: ending it, so that the session ends \
         and the login screen comes back (`coredumpctl` has where it was stuck)",
        quiet.as_secs()
    );
    process::abort();
}

/// Starts looking, unless the user turned it off. Returns what the main loop has to beat.
pub fn start() -> Heartbeat {
    let heartbeat = Heartbeat::new();
    heartbeat.beat();
    match limit_from(env::var_os("SYSDECK_WM_WATCHDOG").as_deref()) {
        Some(limit) => {
            // Detached: it ends with the process.
            let _ = watch(heartbeat.clone(), limit, BEAT_EVERY, end_the_session);
        }
        None => eprintln!("sysdeck-wm: the watchdog is off"),
    }
    heartbeat
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
