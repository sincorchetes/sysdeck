//! A service that follows nothing is worse than one that is not there: it is `active` and it
//! keeps no history. When the clipboard is no longer followed (the compositor went, or took the
//! device away) the service ends, with a failure, and the user manager starts it again
//! (`Restart=on-failure`) when the session has a compositor.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use tokio::sync::Notify;

/// Whether the clipboard stopped being followed.
#[derive(Clone, Default)]
pub struct Lost(Arc<AtomicBool>);

impl Lost {
    pub fn happened(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Runs `follow` on a thread of its own. When it ends, whatever way, it says so on stderr, marks
/// the loss and wakes `quit`, which the service waits on (a permit is kept, so it is not missed
/// if the service is not waiting yet).
pub fn keep_following<F>(follow: F, quit: Arc<Notify>) -> Lost
where
    F: FnOnce() -> Result<(), String> + Send + 'static,
{
    let lost = Lost::default();
    let mark = lost.clone();
    thread::spawn(move || {
        match follow() {
            Err(error) => {
                eprintln!("sysdeck-clipboardd: the clipboard is no longer followed: {error}")
            }
            Ok(()) => eprintln!("sysdeck-clipboardd: the compositor took the clipboard away"),
        }
        mark.0.store(true, Ordering::SeqCst);
        quit.notify_one();
    });
    lost
}

#[cfg(test)]
#[path = "lasting_tests.rs"]
mod tests;
