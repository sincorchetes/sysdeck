use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Outbox, Update};
use tokio::sync::mpsc;

use super::{tests_support::Fake, *};

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = tokio::time::timeout(Duration::from_secs(2), updates.recv())
        .await
        .expect("timed out")
        .expect("job alive");
    *update.message.downcast::<Message>().expect("Apps message")
}

#[tokio::test]
async fn job_emits_initial_snapshot_and_refreshes_after_launch() {
    let fake = Arc::new(Fake::default());
    let (tx, rx) = mpsc::channel(8);
    let (out_tx, mut out_rx) = mpsc::channel(16);
    let svc: Arc<dyn Apps> = fake.clone();
    let task = tokio::spawn(run(
        svc,
        rx,
        Outbox::new(ID, out_tx),
        Duration::from_secs(3600),
    ));

    assert!(matches!(next(&mut out_rx).await, Message::Snapshot(Ok(_))));

    tx.send(Request::Act(Action::LaunchTransient {
        name: "Firefox".into(),
        program: "firefox".into(),
        args: vec![],
        gpu: None,
    }))
    .await
    .unwrap();
    assert!(matches!(
        next(&mut out_rx).await,
        Message::Done(Ok(Outcome::Launched(_)))
    ));
    assert!(matches!(next(&mut out_rx).await, Message::Snapshot(Ok(_))));
    assert_eq!(fake.actions.lock().unwrap().len(), 1);

    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(2), task).await;
}
