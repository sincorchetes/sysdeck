use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::future::BoxFuture;
use sysdeck_panel::Update;
use tokio::sync::mpsc;

use super::*;

#[derive(Default)]
pub struct Fake {
    pub snapshot: Mutex<Snapshot>,
    pub refuse: bool,
    pub actions: Mutex<Vec<Action>>,
}

impl Firmware for Fake {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        let snap = self.snapshot.lock().unwrap().clone();
        Box::pin(async move { Ok(snap) })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        self.actions.lock().unwrap().push(action);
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
        Box::pin(async move {
            events.closed().await;
            Ok(())
        })
    }
}

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = tokio::time::timeout(Duration::from_secs(2), updates.recv())
        .await
        .expect("timed out")
        .expect("job alive");
    *update
        .message
        .downcast::<Message>()
        .expect("Firmware message")
}

#[tokio::test]
async fn job_emits_initial_snapshot_and_refreshes_after_action() {
    let fake = Arc::new(Fake::default());
    let (act_tx, act_rx) = mpsc::channel(4);
    let (tx, mut rx) = mpsc::channel(16);
    let timing = Timing {
        fallback: Duration::from_secs(3600),
        settle: Duration::from_millis(10),
        retry: Duration::from_secs(3600),
    };
    let svc: Arc<dyn Firmware> = fake.clone();
    let task = tokio::spawn(run(svc, act_rx, Outbox::new(ID, tx), timing));

    assert!(matches!(next(&mut rx).await, Message::Snapshot(Ok(_))));
    act_tx.send(Action::RefreshMetadata).await.unwrap();
    assert!(matches!(next(&mut rx).await, Message::Done(Ok(()))));
    assert!(matches!(next(&mut rx).await, Message::Snapshot(Ok(_))));
    assert_eq!(*fake.actions.lock().unwrap(), [Action::RefreshMetadata]);
    task.abort();
}
