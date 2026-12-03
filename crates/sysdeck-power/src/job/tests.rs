use std::time::Duration;

use sysdeck_panel::Update;
use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::fake::{Fake, Machine};

const WAIT: Duration = Duration::from_secs(5);

struct Running {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
}

impl Running {
    fn start(connection: zbus::Connection) -> Self {
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, updates) = mpsc::channel(32);
        let out = Outbox::new(ID, tx);
        // A long refresh: what is read after a command is read because of what it announced.
        tokio::spawn(watch(
            Power::new(connection),
            command_rx,
            out,
            Duration::from_secs(60),
            Auto::new(false),
        ));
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

#[tokio::test]
async fn the_state_is_reported_at_once() {
    let fake = Fake::start(Machine::default()).await;
    let mut running = Running::start(fake.client().await);
    let Message::Snapshot(Ok(snapshot)) = running.next().await else {
        panic!("a snapshot");
    };
    assert_eq!(snapshot.active, "balanced");
}

#[tokio::test]
async fn a_change_of_profile_is_done_and_then_read_because_the_daemon_announced_it() {
    let fake = Fake::start(Machine::default()).await;
    let mut running = Running::start(fake.client().await);
    running.next().await;
    running
        .commands
        .send(Command::Set("performance".into()))
        .await
        .unwrap();
    assert!(matches!(running.next().await, Message::Done(Ok(()))));
    let Message::Snapshot(Ok(snapshot)) = running.next().await else {
        panic!("a snapshot");
    };
    assert_eq!(snapshot.active, "performance");
}

#[tokio::test]
async fn a_refusal_is_told_and_asking_to_read_again_reads() {
    let fake = Fake::start(Machine {
        refuses: true,
        ..Machine::default()
    })
    .await;
    let mut running = Running::start(fake.client().await);
    running.next().await;
    running
        .commands
        .send(Command::Set("performance".into()))
        .await
        .unwrap();
    assert!(matches!(running.next().await, Message::Done(Err(m)) if m.contains("not allowed")));
    running.commands.send(Command::Refresh).await.unwrap();
    let (mut done, mut read) = (false, false);
    while !(done && read) {
        match running.next().await {
            Message::Done(Ok(())) => done = true,
            Message::Snapshot(Ok(_)) => read = true,
            other => panic!("{other:?}"),
        }
    }
}

#[tokio::test]
async fn without_the_daemon_the_panel_is_told_so() {
    let bus = PrivateBus::start();
    let mut running = Running::start(bus.connect().await);
    assert!(matches!(
        running.next().await,
        Message::Snapshot(Err(Failure::Unavailable))
    ));
}

#[tokio::test]
async fn the_job_ends_when_the_panel_is_gone() {
    let fake = Fake::start(Machine::default()).await;
    let (commands, command_rx) = mpsc::channel(1);
    let (tx, updates) = mpsc::channel(8);
    let task = tokio::spawn(watch(
        Power::new(fake.client().await),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_secs(60),
        Auto::new(false),
    ));
    drop(commands);
    drop(updates);
    assert!(timeout(WAIT, task).await.is_ok());
}
