//! A beat on the connection of the compositor. Several threads read from it, each with its own
//! queue, and what one reads for another is only seen by the other when it next wakes: one
//! that waits for an answer that was already read by someone else would wait until the
//! compositor says something else. A question every so often makes sure it does.
//!
//! The beat is only needed **while someone waits for an answer**: the window that asks what to
//! share, and a screen being shared. It used to go on as long as the program did, and asked the
//! compositor something 20 times a second for nobody, which woke the compositor as many times.
//! Now the thread sleeps until a [`Needed`] is held, and goes back to sleep when the last one
//! is dropped.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use wayland_client::protocol::wl_callback::WlCallback;
use wayland_client::{Connection, Dispatch, QueueHandle};

const EVERY: Duration = Duration::from_millis(50);

/// What the queue of the beat dispatches to: nothing is done with the answers.
struct Pulse;

impl Dispatch<WlCallback, ()> for Pulse {
    fn event(
        _: &mut Self,
        _: &WlCallback,
        _: <WlCallback as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// How many are waiting for an answer, and who is told when that changes.
#[derive(Default)]
struct Waiting {
    count: Mutex<usize>,
    changed: Condvar,
}

impl Waiting {
    fn lock(&self) -> MutexGuard<'_, usize> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn one_more(&self) {
        let mut count = self.lock();
        *count = count.saturating_add(1);
        self.changed.notify_all();
    }

    fn one_less(&self) {
        let mut count = self.lock();
        *count = count.saturating_sub(1);
        self.changed.notify_all();
    }

    /// Sleeps while nobody waits, with no wake-up at all.
    fn sleep_until_needed(&self) {
        let mut count = self.lock();
        while *count == 0 {
            count = self
                .changed
                .wait(count)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Rests `EVERY`, or less if the last one that waited is gone.
    fn rest(&self) {
        let count = self.lock();
        let _ = self
            .changed
            .wait_timeout_while(count, EVERY, |count| *count > 0)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// What the portal holds to ask for the beat when it waits for something.
#[derive(Clone)]
pub struct Beat {
    waiting: Arc<Waiting>,
}

/// Held for as long as something waits for an answer: the beat goes on while any is alive.
pub struct Needed {
    waiting: Arc<Waiting>,
}

impl Drop for Needed {
    fn drop(&mut self) {
        self.waiting.one_less();
    }
}

impl Beat {
    /// Starts the thread, which sleeps until the beat is needed and lasts as long as the program.
    pub fn start(connection: &Connection) -> Self {
        let beat = Self::idle();
        let (connection, waiting) = (connection.clone(), beat.waiting.clone());
        thread::spawn(move || {
            let mut queue = connection.new_event_queue::<Pulse>();
            let handle = queue.handle();
            loop {
                waiting.sleep_until_needed();
                connection.display().sync(&handle, ());
                if connection.flush().is_err() || queue.dispatch_pending(&mut Pulse).is_err() {
                    return;
                }
                waiting.rest();
            }
        });
        beat
    }

    /// A beat with no thread behind it: what the tests that do not use the compositor hold.
    pub fn idle() -> Self {
        Self {
            waiting: Arc::new(Waiting::default()),
        }
    }

    /// Says that someone waits for an answer: the beat goes on until the result is dropped.
    pub fn needed(&self) -> Needed {
        self.waiting.one_more();
        Needed {
            waiting: self.waiting.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
