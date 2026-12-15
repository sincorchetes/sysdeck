//! A source that follows a server (the sound server, NetworkManager...) on threads of its own,
//! which end when the source is dropped, so an indicator that is turned off keeps no
//! connection. One thread watches for changes and one reads, so a slow reading never stops
//! the watching and several changes in a row are read once.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use sysdeck_core::bar_indicators::Indicator;
use tokio::sync::mpsc;

use crate::{source::Source, state::State};

/// How the server is asked, so that the tests need none.
pub struct Server {
    /// What the indicator shows now; `None` when there is nothing to show.
    pub read: fn() -> Option<State>,
    /// Sends `()` for each change until the receiver is gone; blocks.
    pub follow: fn(&mpsc::Sender<()>),
}

pub struct Watcher {
    indicator: Indicator,
    latest: Arc<Mutex<Option<State>>>,
    /// Wakes the thread that reads, so that it sees the source is gone.
    wake: mpsc::Sender<()>,
    stopped: Arc<AtomicBool>,
}

impl Watcher {
    /// Starts following `server`. `changed` is told each time what is shown may be another
    /// thing, from a thread that is not the caller's.
    pub fn start(
        indicator: Indicator,
        server: Server,
        changed: impl Fn() + Send + 'static,
    ) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let stopped = Arc::new(AtomicBool::new(false));
        let (wake, mut events) = mpsc::channel::<()>(1);
        let watcher = wake.clone();
        thread::spawn(move || (server.follow)(&watcher));
        let (shared, gone) = (latest.clone(), stopped.clone());
        thread::spawn(move || {
            loop {
                if gone.load(Ordering::SeqCst) {
                    return;
                }
                *shared.lock().unwrap_or_else(PoisonError::into_inner) = (server.read)();
                changed();
                if events.blocking_recv().is_none() {
                    return;
                }
            }
        });
        Self {
            indicator,
            latest,
            wake,
            stopped,
        }
    }
}

impl Source for Watcher {
    fn indicator(&self) -> Indicator {
        self.indicator
    }

    fn read(&mut self) -> Option<State> {
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = self.wake.try_send(());
    }
}

#[cfg(test)]
mod tests;
