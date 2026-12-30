//! How long a call on the bus is waited for, with no runtime: the programs of the session that
//! wait on a thread of their own with `block_on` have no timer, and a peer that never answers
//! would hold them for ever.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;

use futures_lite::future::or;

/// What `work` gives, or `None` if it takes longer than `patience`.
pub async fn within<T>(patience: Duration, work: impl Future<Output = T>) -> Option<T> {
    or(async { Some(work.await) }, async {
        Timer::after(patience).await;
        None
    })
    .await
}

/// A wait that needs no runtime: a thread sleeps and wakes it.
struct Timer(Arc<Mutex<(bool, Option<Waker>)>>);

impl Timer {
    fn after(delay: Duration) -> Self {
        let state = Arc::new(Mutex::new((false, None::<Waker>)));
        let sleeper = Arc::clone(&state);
        thread::spawn(move || {
            thread::sleep(delay);
            let mut state = sleeper.lock().unwrap_or_else(PoisonError::into_inner);
            state.0 = true;
            if let Some(waker) = state.1.take() {
                waker.wake();
            }
        });
        Self(state)
    }
}

impl Future for Timer {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.0 {
            Poll::Ready(())
        } else {
            state.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use futures_lite::future::{block_on, pending};

    use super::*;

    #[test]
    fn what_answers_in_time_is_given() {
        let given = block_on(within(Duration::from_secs(5), async { 7 }));
        assert_eq!(given, Some(7));
    }

    #[test]
    fn what_never_answers_is_given_up_on_after_the_patience() {
        let start = Instant::now();
        let given = block_on(within(Duration::from_millis(100), pending::<()>()));
        assert_eq!(given, None);
        let waited = start.elapsed();
        assert!(waited >= Duration::from_millis(100), "{waited:?}");
        assert!(waited < Duration::from_secs(3), "{waited:?}");
    }
}
