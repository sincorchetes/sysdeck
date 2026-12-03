use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::fake::{Fake, Machine};

const WAIT: Duration = Duration::from_secs(5);

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    *update.message.downcast::<Message>().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_state_is_reported_and_a_change_is_done_and_then_read_again() {
    let fake = Fake::start(Machine::default()).await;
    let (commands, command_rx) = mpsc::channel(4);
    let (tx, mut updates) = mpsc::channel(32);
    tokio::spawn(watch(
        System::reading(fake.client().await, "/x".into()),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_secs(60),
    ));
    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    commands.send(Command::SetZone("UTC".into())).await.unwrap();
    let mut done = false;
    let mut readings = 0;
    while !done || readings < 2 {
        match next(&mut updates).await {
            Message::Done(result) => {
                assert_eq!(result, Ok(()));
                done = true;
            }
            Message::Snapshot(_) => readings += 1,
        }
    }
    assert_eq!(*fake.calls.lock().unwrap(), ["SetTimezone UTC true"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_is_told_and_the_job_goes_on() {
    let fake = Fake::start(Machine {
        refuses: true,
        ..Machine::default()
    })
    .await;
    let (commands, command_rx) = mpsc::channel(4);
    let (tx, mut updates) = mpsc::channel(32);
    tokio::spawn(watch(
        System::reading(fake.client().await, "/x".into()),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_secs(60),
    ));
    commands.send(Command::SetZone("UTC".into())).await.unwrap();
    loop {
        if let Message::Done(result) = next(&mut updates).await {
            assert_eq!(result, Err("Read-only file system".to_owned()));
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_ends_when_the_panel_is_gone() {
    let fake = Fake::start(Machine::default()).await;
    let (commands, command_rx) = mpsc::channel(1);
    let (tx, updates) = mpsc::channel(8);
    let task = tokio::spawn(watch(
        System::reading(fake.client().await, "/x".into()),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_secs(60),
    ));
    drop(commands);
    drop(updates);
    assert!(timeout(WAIT, task).await.is_ok());
}
