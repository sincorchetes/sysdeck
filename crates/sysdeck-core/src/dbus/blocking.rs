//! Waiting for the system bus from a thread of our own (the indicators of the bar), without
//! making a connection for each thing asked: the first call makes it, the rest use it, and one
//! that failed is forgotten so that the next call makes it again.

use std::future::Future;
use std::sync::{Mutex, PoisonError};

use zbus::Connection;

/// The connection every caller of [`system`] shares.
static SHARED: Mutex<Option<Connection>> = Mutex::new(None);

/// Runs `work` to its end on a runtime of its own. `None` if the runtime cannot be made.
pub fn block<T>(work: impl Future<Output = T>) -> Option<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    Some(runtime.block_on(work))
}

/// The connection to the system bus, shared by the whole process: made when it is first
/// asked for. Its tasks are not those of the runtime that made it (`zbus` has an executor of
/// its own), so it outlives that runtime.
pub async fn system() -> Option<Connection> {
    let kept = SHARED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if kept.is_some() {
        return kept;
    }
    let made = Connection::system().await.ok()?;
    // Two threads may have made one at the same time: the first is the one that is kept.
    let mut slot = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    Some(slot.get_or_insert(made).clone())
}

/// Forgets the connection, because what was asked of it failed: the next call makes a new one.
pub fn forget() {
    *SHARED.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_is_run_to_its_end_and_its_answer_comes_back() {
        assert_eq!(block(async { 6 * 7 }), Some(42));
    }

    #[test]
    fn forgetting_with_nothing_kept_does_nothing() {
        forget();
        forget();
        assert!(
            SHARED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none()
        );
    }
}
