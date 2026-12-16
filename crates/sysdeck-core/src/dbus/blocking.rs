//! Waiting for the system bus from a thread of our own (the indicators of the bar), without
//! making a connection for each thing asked: the first call makes it, the rest use it, and one
//! that failed is forgotten so that the next call makes it again. Also what the indicators that
//! follow a server share: forgetting the connection when a reading failed, and telling of a
//! burst of changes once.

use std::future::Future;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use futures_util::{FutureExt, Stream, StreamExt};
use tokio::sync::mpsc;
use zbus::Connection;

/// How long a change waits for the ones that follow it, so a burst is read once.
pub const SETTLE: Duration = Duration::from_millis(500);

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

/// What was read, or `None` and the shared connection forgotten, so the next call makes a new
/// one.
pub fn or_forget<T, E>(read: Result<T, E>) -> Option<T> {
    let read = read.ok();
    if read.is_none() {
        forget();
    }
    read
}

/// Tells `events` of `changes`, once for each burst of them: a change waits [`SETTLE`] for the
/// ones that follow it. Ends when `changes` does, or when nobody listens to `events`.
pub async fn settle<T>(mut changes: impl Stream<Item = T> + Unpin, events: &mpsc::Sender<()>) {
    while !events.is_closed() && changes.next().await.is_some() {
        tokio::time::sleep(SETTLE).await;
        while changes.next().now_or_never().flatten().is_some() {}
        // A full queue already has a reading coming.
        let _ = events.try_send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream_of(
        mut receiver: mpsc::UnboundedReceiver<()>,
    ) -> std::pin::Pin<Box<dyn Stream<Item = ()> + Send>> {
        Box::pin(futures_util::stream::poll_fn(move |cx| {
            receiver.poll_recv(cx)
        }))
    }

    #[tokio::test(start_paused = true)]
    async fn a_burst_of_changes_is_told_once_and_a_later_one_again() {
        let (tell, mut told) = mpsc::channel(8);
        let (send, changes) = mpsc::unbounded_channel::<()>();
        let task = tokio::spawn(async move { settle(stream_of(changes), &tell).await });
        for _ in 0..5 {
            send.send(()).unwrap();
        }
        tokio::time::sleep(SETTLE * 2).await;
        assert!(told.try_recv().is_ok(), "the burst was told");
        assert!(told.try_recv().is_err(), "and told once");
        send.send(()).unwrap();
        tokio::time::sleep(SETTLE * 2).await;
        assert!(told.try_recv().is_ok(), "a later change is told again");
        drop(send);
        task.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_is_not_told_before_it_has_settled() {
        let (tell, mut told) = mpsc::channel(8);
        let (send, changes) = mpsc::unbounded_channel::<()>();
        let task = tokio::spawn(async move { settle(stream_of(changes), &tell).await });
        send.send(()).unwrap();
        tokio::time::sleep(SETTLE / 2).await;
        assert!(told.try_recv().is_err());
        drop(send);
        task.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_told_once_nobody_listens() {
        let (tell, told) = mpsc::channel(8);
        drop(told);
        let (send, changes) = mpsc::unbounded_channel::<()>();
        send.send(()).unwrap();
        // Returns at once: with the receiver gone there is nothing to wait for.
        settle(stream_of(changes), &tell).await;
    }

    #[test]
    fn what_was_read_comes_back_and_a_failure_is_nothing() {
        assert_eq!(or_forget::<_, ()>(Ok(3)), Some(3));
        assert_eq!(or_forget::<u8, _>(Err("no")), None);
    }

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
