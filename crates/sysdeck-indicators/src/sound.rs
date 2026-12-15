//! The sound indicator: the level and the mute of the output in use, followed from the sound
//! server on threads of its own, which end when the source is dropped, so an indicator that is
//! turned off keeps no connection. The server is read like the Audio panel reads it.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use sysdeck_audio::default_output::{self, Output};
use sysdeck_core::bar_indicators::Indicator;
use tokio::sync::mpsc;

use crate::{
    source::Source,
    state::{Sound, State},
};

/// How the server is asked, so that the tests need none.
pub struct Server {
    pub read: fn() -> Option<Output>,
    /// Sends `()` for each change until the receiver is gone; blocks.
    pub follow: fn(&mpsc::Sender<()>),
}

/// The real one.
pub const PIPEWIRE: Server = Server {
    read: default_output::read,
    follow: default_output::follow,
};

pub struct SoundSource {
    latest: Arc<Mutex<Option<State>>>,
    /// Wakes the thread that reads, so that it sees the source is gone.
    wake: mpsc::Sender<()>,
    stopped: Arc<AtomicBool>,
}

/// What the bar shows of an output.
pub fn state_of(output: Option<Output>) -> Option<State> {
    output.map(|output| {
        if output.muted {
            State::Sound(Sound::Muted)
        } else {
            State::Sound(Sound::Level(
                u8::try_from(output.percent).unwrap_or(u8::MAX),
            ))
        }
    })
}

impl SoundSource {
    /// Starts following `server`. `changed` is told each time what is shown may be another
    /// thing, from a thread that is not the caller's.
    pub fn start(server: Server, changed: impl Fn() + Send + 'static) -> Self {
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
                let state = state_of((server.read)());
                *shared.lock().unwrap_or_else(PoisonError::into_inner) = state;
                changed();
                if events.blocking_recv().is_none() {
                    return;
                }
            }
        });
        Self {
            latest,
            wake,
            stopped,
        }
    }
}

impl Source for SoundSource {
    fn indicator(&self) -> Indicator {
        Indicator::Sound
    }

    fn read(&mut self) -> Option<State> {
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for SoundSource {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = self.wake.try_send(());
    }
}

#[cfg(test)]
mod tests;
