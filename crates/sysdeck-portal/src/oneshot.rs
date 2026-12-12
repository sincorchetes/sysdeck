//! One answer from one thread to a future that waits for it, with no timer and no dependency.
//! The thread of the window sends it; the D-Bus side awaits it.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
    /// The sender is gone: nothing more will come.
    gone: bool,
}

pub struct Sender<T>(Arc<Mutex<Slot<T>>>);
pub struct Receiver<T>(Arc<Mutex<Slot<T>>>);

pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let slot = Arc::new(Mutex::new(Slot {
        value: None,
        waker: None,
        gone: false,
    }));
    (Sender(slot.clone()), Receiver(slot))
}

fn open<T>(slot: &Mutex<Slot<T>>) -> MutexGuard<'_, Slot<T>> {
    // Every change is one assignment: a panic cannot leave it half done.
    slot.lock().unwrap_or_else(|gone| gone.into_inner())
}

impl<T> Sender<T> {
    pub fn send(self, value: T) {
        open(&self.0).value = Some(value);
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let mut slot = open(&self.0);
        slot.gone = true;
        if let Some(waker) = slot.waker.take() {
            waker.wake();
        }
    }
}

/// Waits for the answer: `None` if the sender went without giving one.
impl<T> Future for Receiver<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<T>> {
        let mut slot = open(&self.0);
        if let Some(value) = slot.value.take() {
            return Poll::Ready(Some(value));
        }
        if slot.gone {
            return Poll::Ready(None);
        }
        slot.waker = Some(context.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use futures_lite::future::block_on;

    use super::*;

    #[test]
    fn what_was_sent_before_waiting_arrives() {
        let (sender, receiver) = channel();
        sender.send(7);
        assert_eq!(block_on(receiver), Some(7));
    }

    #[test]
    fn what_is_sent_from_another_thread_wakes_the_wait() {
        let (sender, receiver) = channel();
        let thread = thread::spawn(move || sender.send("hi"));
        assert_eq!(block_on(receiver), Some("hi"));
        thread.join().unwrap();
    }

    #[test]
    fn a_sender_that_goes_without_answering_ends_the_wait() {
        let (sender, receiver) = channel::<u8>();
        let thread = thread::spawn(move || drop(sender));
        assert_eq!(block_on(receiver), None);
        thread.join().unwrap();
    }
}
