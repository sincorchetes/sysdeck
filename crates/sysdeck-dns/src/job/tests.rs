use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::{
    fake::{Fake, Machine},
    model::Query,
};

const WAIT: Duration = Duration::from_secs(5);

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    *update.message.downcast::<Message>().unwrap()
}

fn start(
    fake: &Fake,
    connection: zbus::Connection,
) -> (mpsc::Sender<Command>, mpsc::Receiver<Update>) {
    let _ = fake;
    let (commands, command_rx) = mpsc::channel(4);
    let (tx, updates) = mpsc::channel(32);
    tokio::spawn(watch(
        Resolver::reading(connection, "/nonexistent".into()),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_secs(60),
    ));
    (commands, updates)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_state_is_reported_and_a_lookup_answers_apart_from_the_rest() {
    let fake = Fake::start(Machine::default()).await;
    let (commands, mut updates) = start(&fake, fake.client().await);
    assert!(matches!(next(&mut updates).await, Message::Snapshot(Ok(_))));
    commands
        .send(Command::Lookup(Query::Name("kernel.org".into())))
        .await
        .unwrap();
    loop {
        if let Message::Looked(result) = next(&mut updates).await {
            assert_eq!(result.unwrap().results.len(), 2);
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_lookup_is_a_lookup_message_and_a_failed_flush_is_a_done_one() {
    let fake = Fake::start(Machine {
        nothing_found: true,
        refuses: true,
    })
    .await;
    let (commands, mut updates) = start(&fake, fake.client().await);
    let _ = next(&mut updates).await;
    commands
        .send(Command::Lookup(Query::Name("x.invalid".into())))
        .await
        .unwrap();
    commands.send(Command::Flush).await.unwrap();
    let (mut looked, mut done) = (false, false);
    while !(looked && done) {
        match next(&mut updates).await {
            Message::Looked(Err(_)) => looked = true,
            Message::Done(Err(_)) => done = true,
            _ => {}
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_flush_is_followed_by_a_reading() {
    let fake = Fake::start(Machine::default()).await;
    let (commands, mut updates) = start(&fake, fake.client().await);
    let _ = next(&mut updates).await;
    commands.send(Command::Flush).await.unwrap();
    let mut readings = 0;
    let mut done = false;
    while !done || readings < 1 {
        match next(&mut updates).await {
            Message::Done(r) => {
                assert_eq!(r, Ok(()));
                done = true;
            }
            Message::Snapshot(_) if done => readings += 1,
            _ => {}
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_ends_when_the_panel_is_gone() {
    let fake = Fake::start(Machine::default()).await;
    let (commands, updates) = start(&fake, fake.client().await);
    drop(commands);
    drop(updates);
    tokio::time::sleep(Duration::from_millis(50)).await;
}
