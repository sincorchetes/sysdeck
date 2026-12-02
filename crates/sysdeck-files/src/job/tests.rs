use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::fake::{MemoryFs, dir, file};

const WAIT: Duration = Duration::from_secs(5);

struct Serving {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
}

impl Serving {
    fn start(disk: MemoryFs) -> Self {
        Self::with_courier(disk, crate::fake::FakeCourier::with(vec![]))
    }

    fn with_courier(disk: MemoryFs, courier: crate::fake::FakeCourier) -> Self {
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, updates) = mpsc::channel(32);
        let out = Outbox::new(ID, tx);
        tokio::spawn(serve(command_rx, Arc::new(disk), Arc::new(courier), out));
        Self { commands, updates }
    }

    async fn next(&mut self) -> Message {
        let update = timeout(WAIT, self.updates.recv())
            .await
            .expect("a message")
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    }
}

fn disk() -> MemoryFs {
    MemoryFs::default()
        .folder("/home", vec![dir("ana"), file("notes.txt", 12)])
        .text("/home/notes.txt", &["hello"])
}

#[tokio::test]
async fn a_folder_is_listed_and_answered_with_the_id_and_the_role_it_was_asked_with() {
    let mut job = Serving::start(disk());
    let list = Command::List {
        id: 7,
        path: "/home".into(),
        role: Role::Current,
    };
    job.commands.send(list).await.unwrap();
    let Message::Listed { id, role, result } = job.next().await else {
        panic!("expected a listing");
    };
    assert_eq!((id, role), (7, Role::Current));
    assert_eq!(result.unwrap().entries.len(), 2);
}

#[tokio::test]
async fn a_preview_is_answered_with_its_id() {
    let mut job = Serving::start(disk());
    let preview = Command::Preview {
        id: 3,
        path: "/home/notes.txt".into(),
        kind: Kind::File,
    };
    job.commands.send(preview).await.unwrap();
    let Message::Previewed { id, result } = job.next().await else {
        panic!("expected a preview");
    };
    assert_eq!(id, 3);
    assert!(matches!(result.unwrap(), Preview::Text { .. }));
}

#[tokio::test]
async fn what_cannot_be_read_is_told_as_a_reason_and_not_as_a_panic() {
    let mut job = Serving::start(disk());
    let list = Command::List {
        id: 1,
        path: "/nope".into(),
        role: Role::Parent,
    };
    job.commands.send(list).await.unwrap();
    let Message::Listed { result, .. } = job.next().await else {
        panic!("expected a listing");
    };
    assert!(result.is_err());
    let preview = Command::Preview {
        id: 2,
        path: "/nope/x".into(),
        kind: Kind::File,
    };
    job.commands.send(preview).await.unwrap();
    let Message::Previewed { result, .. } = job.next().await else {
        panic!("expected a preview");
    };
    assert!(result.is_err());
}

#[tokio::test]
async fn requests_are_answered_one_after_the_other_and_the_job_ends_with_its_panel() {
    let mut job = Serving::start(disk());
    for id in 1..=3 {
        let list = Command::List {
            id,
            path: "/home".into(),
            role: Role::Current,
        };
        job.commands.send(list).await.unwrap();
    }
    let mut seen = Vec::new();
    for _ in 0..3 {
        let Message::Listed { id, .. } = job.next().await else {
            panic!("expected a listing");
        };
        seen.push(id);
    }
    seen.sort_unstable();
    assert_eq!(seen, [1, 2, 3]);
    drop(job.commands);
    assert!(
        timeout(WAIT, job.updates.recv()).await.unwrap().is_none(),
        "it ended"
    );
}

#[tokio::test]
async fn the_devices_are_asked_of_the_courier() {
    let courier = crate::fake::FakeCourier::with(vec![("Phone", "AA:BB:CC:DD:EE:01")]);
    let mut serving = Serving::with_courier(MemoryFs::default(), courier);
    serving.commands.send(Command::Devices).await.unwrap();
    let Message::Devices(Ok(peers)) = serving.next().await else {
        panic!("the devices");
    };
    assert_eq!(peers.len(), 1);
}

#[tokio::test]
async fn a_sending_tells_how_far_it_is_and_then_how_it_ended() {
    let courier = crate::fake::FakeCourier::with(vec![]);
    let mut serving = Serving::with_courier(MemoryFs::default(), courier);
    let peer = crate::send::Peer {
        address: "AA:BB:CC:DD:EE:01".into(),
        name: "Phone".into(),
    };
    serving
        .commands
        .send(Command::Send {
            peer,
            files: vec!["/tmp/a".into()],
            cancel: Cancel::default(),
        })
        .await
        .unwrap();
    assert!(matches!(serving.next().await, Message::Progress(step) if step.sent == 5));
    assert!(matches!(serving.next().await, Message::Sent(Ok(1))));
}

#[test]
fn what_is_not_for_the_disk_is_not_answered_by_it() {
    let disk = MemoryFs::default();
    assert!(answer(&disk, Command::Devices).is_none());
}
