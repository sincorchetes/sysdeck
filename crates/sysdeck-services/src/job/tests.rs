use std::sync::Mutex;

use futures_util::future::BoxFuture;
use sysdeck_panel::Update;

use super::*;

/// A systemd that records what it is asked.
#[derive(Default)]
pub struct Fake {
    pub calls: Mutex<Vec<String>>,
    pub refuse: bool,
}

impl Systemd for Fake {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, String>> {
        Box::pin(async { Ok(Snapshot::default()) })
    }

    fn control(&self, unit: &str, action: UnitAction) -> BoxFuture<'_, Result<(), String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{} {unit}", action.name()));
        let refuse = self.refuse;
        Box::pin(async move { if refuse { Err("no".into()) } else { Ok(()) } })
    }

    fn enablement(&self, unit: &str, change: Enablement) -> BoxFuture<'_, Result<(), String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{} {unit}", change.name()));
        Box::pin(async { Ok(()) })
    }
}

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = tokio::time::timeout(Duration::from_secs(2), updates.recv())
        .await
        .expect("the job answers")
        .expect("the job is alive");
    *update
        .message
        .downcast::<Message>()
        .expect("a message of the panel")
}

#[tokio::test]
async fn a_command_is_done_then_the_services_are_read_again_at_once() {
    let fake = Arc::new(Fake::default());
    let (commands, receiver) = mpsc::channel(4);
    let (tx, mut updates) = mpsc::channel(16);
    let out = Outbox::new(ID, tx);
    tokio::spawn(run(fake.clone(), receiver, out, Duration::from_secs(3600)));
    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    commands
        .send(Command::Control {
            unit: "a.service".into(),
            action: UnitAction::Restart,
        })
        .await
        .unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Ok(()))));
    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    commands
        .send(Command::Enablement {
            unit: "a.service".into(),
            change: Enablement::Mask,
        })
        .await
        .unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Ok(()))));
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["restart a.service", "mask a.service"]
    );
}

#[tokio::test]
async fn a_refusal_is_the_answer_to_the_command() {
    let fake = Arc::new(Fake {
        refuse: true,
        ..Fake::default()
    });
    let (commands, receiver) = mpsc::channel(4);
    let (tx, mut updates) = mpsc::channel(16);
    tokio::spawn(run(
        fake,
        receiver,
        Outbox::new(ID, tx),
        Duration::from_secs(3600),
    ));
    next(&mut updates).await;
    commands
        .send(Command::Control {
            unit: "a.service".into(),
            action: UnitAction::Stop,
        })
        .await
        .unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Err(r)) if r == "no"));
}
