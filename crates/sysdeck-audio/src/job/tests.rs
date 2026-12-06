use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use futures_util::future::BoxFuture;
use sysdeck_panel::Update;

use super::*;
use crate::model::Target;

/// A server that records what it is asked and answers at once. Following it sends
/// `events` events and then stays quiet, or fails at once when `drops` is set.
#[derive(Default)]
pub struct Fake {
    pub snapshot: Mutex<Snapshot>,
    pub acted: Mutex<Vec<Action>>,
    pub refuse: bool,
    pub events: usize,
    pub drops: bool,
    pub reads: AtomicUsize,
    pub follows: AtomicUsize,
}

impl Sound for Fake {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(self.snapshot.lock().unwrap().clone()) })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        self.acted.lock().unwrap().push(action);
        let refuse = self.refuse;
        Box::pin(async move {
            if refuse {
                Err(Trouble::Other("refused".into()))
            } else {
                Ok(())
            }
        })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        self.follows.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move {
            if self.drops {
                return Err(Trouble::Other("lost".into()));
            }
            for _ in 0..self.events {
                let _ = events.send(()).await;
            }
            events.closed().await;
            Ok(())
        })
    }
}

/// Waits that are long unless a test shortens the one it is about.
const LONG: Duration = Duration::from_secs(3600);

fn timing(fallback: Duration, settle: Duration, retry: Duration) -> Timing {
    Timing {
        fallback,
        settle,
        retry,
    }
}

fn mute() -> Action {
    Action::Mute {
        target: Target::Output(1),
        muted: true,
    }
}

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = tokio::time::timeout(Duration::from_secs(2), updates.recv())
        .await
        .expect("an answer in time")
        .expect("the job is alive");
    *update
        .message
        .downcast::<Message>()
        .expect("a message of this panel")
}

fn start(sound: &Arc<Fake>, timing: Timing) -> (mpsc::Sender<Action>, mpsc::Receiver<Update>) {
    let (actions, waiting) = mpsc::channel(4);
    let (tx, updates) = mpsc::channel(64);
    let sound: Arc<dyn Sound> = sound.clone();
    tokio::spawn(run(sound, waiting, Outbox::new(ID, tx), timing));
    (actions, updates)
}

#[tokio::test]
async fn it_reads_on_start_and_does_what_is_asked_and_reads_again() {
    let sound = Arc::new(Fake::default());
    let (actions, mut updates) = start(&sound, timing(LONG, LONG, LONG));

    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    actions.send(mute()).await.unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Ok(()))));
    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    assert_eq!(*sound.acted.lock().unwrap(), [mute()]);
}

#[tokio::test]
async fn a_change_that_fails_is_told() {
    let sound = Arc::new(Fake {
        refuse: true,
        ..Fake::default()
    });
    let (actions, mut updates) = start(&sound, timing(LONG, LONG, LONG));
    let _ = next(&mut updates).await;
    actions.send(mute()).await.unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Err(_))));
}

#[tokio::test]
async fn an_event_makes_it_read_and_a_burst_of_them_makes_it_read_once() {
    let sound = Arc::new(Fake {
        events: 10,
        ..Fake::default()
    });
    let (_actions, mut updates) = start(&sound, timing(LONG, Duration::from_millis(100), LONG));
    // The reading of the start, and then the one the burst asked for.
    assert!(matches!(next(&mut updates).await, Message::Snapshot(_)));
    assert!(matches!(next(&mut updates).await, Message::Snapshot(_)));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        sound.reads.load(Ordering::Relaxed),
        2,
        "not one for each event"
    );
}

#[tokio::test]
async fn a_lost_connection_is_followed_again_after_the_pause_and_the_fallback_still_reads() {
    let sound = Arc::new(Fake {
        drops: true,
        ..Fake::default()
    });
    let fallback = Duration::from_millis(80);
    let (_actions, mut updates) = start(&sound, timing(fallback, LONG, Duration::from_millis(50)));
    for _ in 0..3 {
        assert!(matches!(next(&mut updates).await, Message::Snapshot(_)));
    }
    assert!(
        sound.follows.load(Ordering::Relaxed) >= 2,
        "it follows again"
    );
}
