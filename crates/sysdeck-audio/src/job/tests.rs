use std::sync::Mutex;

use futures_util::future::BoxFuture;
use sysdeck_panel::Update;

use super::*;
use crate::model::Target;

/// A server that records what it is asked and answers at once.
#[derive(Default)]
pub struct Fake {
    pub snapshot: Mutex<Snapshot>,
    pub acted: Mutex<Vec<Action>>,
    pub refuse: bool,
}

impl Sound for Fake {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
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

#[tokio::test]
async fn it_reads_on_start_and_does_what_is_asked_and_reads_again() {
    let sound = Arc::new(Fake::default());
    let (actions, waiting) = mpsc::channel(4);
    let (tx, mut updates) = mpsc::channel(16);
    let out = Outbox::new(ID, tx);
    tokio::spawn(run(sound.clone(), waiting, out, Duration::from_secs(3600)));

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
    let (actions, waiting) = mpsc::channel(4);
    let (tx, mut updates) = mpsc::channel(16);
    let out = Outbox::new(ID, tx);
    tokio::spawn(run(sound, waiting, out, Duration::from_secs(3600)));
    let _ = next(&mut updates).await;
    actions.send(mute()).await.unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Err(_))));
}
