use std::sync::Mutex;

use futures_util::future::BoxFuture;
use sysdeck_core::unit_file::{Kind, Restart, ServiceSpec};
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

    fn control(
        &self,
        unit: &str,
        action: UnitAction,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{} {unit} {user}", action.name()));
        let refuse = self.refuse;
        Box::pin(async move { if refuse { Err("no".into()) } else { Ok(()) } })
    }

    fn enablement(
        &self,
        unit: &str,
        change: Enablement,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{} {unit} {user}", change.name()));
        Box::pin(async { Ok(()) })
    }

    fn create(&self, unit: NewUnit, start: bool) -> BoxFuture<'_, Result<String, String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("create {} {start}", unit.file_name()));
        Box::pin(async move { Ok(format!("/home/x/.config/systemd/user/{}", unit.file_name())) })
    }

    fn analyze(&self, user: bool) -> BoxFuture<'_, Result<Analysis, String>> {
        self.calls.lock().unwrap().push(format!("analyze {user}"));
        Box::pin(async { Ok(Analysis::default()) })
    }

    fn audit(
        &self,
        user: bool,
    ) -> BoxFuture<'_, Result<Vec<sysdeck_core::security::Report>, String>> {
        self.calls.lock().unwrap().push(format!("audit {user}"));
        Box::pin(async { Ok(vec![]) })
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

fn start(fake: Arc<Fake>) -> (mpsc::Sender<Command>, mpsc::Receiver<Update>) {
    let (commands, receiver) = mpsc::channel(4);
    let (tx, updates) = mpsc::channel(16);
    tokio::spawn(run(
        fake,
        receiver,
        Outbox::new(ID, tx),
        Duration::from_secs(3600),
    ));
    (commands, updates)
}

#[tokio::test]
async fn a_command_is_done_then_the_services_are_read_again_at_once() {
    let fake = Arc::new(Fake::default());
    let (commands, mut updates) = start(fake.clone());
    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    commands
        .send(Command::Control {
            unit: "a.service".into(),
            action: UnitAction::Restart,
            user: true,
        })
        .await
        .unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Ok(None))));
    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    commands
        .send(Command::Enablement {
            unit: "a.service".into(),
            change: Enablement::Mask,
            user: false,
        })
        .await
        .unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Ok(None))));
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["restart a.service true", "mask a.service false"]
    );
}

#[tokio::test]
async fn a_refusal_is_the_answer_to_the_command() {
    let (commands, mut updates) = start(Arc::new(Fake {
        refuse: true,
        ..Fake::default()
    }));
    next(&mut updates).await;
    commands
        .send(Command::Control {
            unit: "a.service".into(),
            action: UnitAction::Stop,
            user: false,
        })
        .await
        .unwrap();
    assert!(matches!(next(&mut updates).await, Message::Done(Err(r)) if r == "no"));
}

#[tokio::test]
async fn a_unit_made_says_where_its_file_is() {
    let fake = Arc::new(Fake::default());
    let (commands, mut updates) = start(fake.clone());
    next(&mut updates).await;
    let spec = ServiceSpec {
        name: "backup".into(),
        description: "d".into(),
        command: "/bin/true".into(),
        kind: Kind::Oneshot,
        restart: Restart::No,
        working_dir: String::new(),
        target: Default::default(),
    };
    commands
        .send(Command::Create {
            unit: NewUnit::Service(spec),
            start: true,
        })
        .await
        .unwrap();
    match next(&mut updates).await {
        Message::Done(Ok(Some(path))) => assert!(path.ends_with("backup.service")),
        other => panic!("{other:?}"),
    }
    assert_eq!(*fake.calls.lock().unwrap(), ["create backup.service true"]);
}
