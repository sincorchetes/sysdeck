use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::{
    fake::{Fake, GSM_PROFILE},
    model::LinkState,
};

const LONG: Duration = Duration::from_secs(60);
const WAIT: Duration = Duration::from_secs(5);

/// A job watching the fake, with the channel it takes commands from and the one it
/// reports on.
struct Watching {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
}

impl Watching {
    async fn start(fake: &Fake, refresh: Duration) -> Self {
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, updates) = mpsc::channel(32);
        let nm = NetworkManager::new(fake.bus.connect().await);
        tokio::spawn(watch(nm, command_rx, Outbox::new(ID, tx), refresh));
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
async fn the_first_thing_it_says_is_the_state() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    let Message::Snapshot(Ok(snapshot)) = job.next().await else {
        panic!("expected a reading");
    };
    assert_eq!(snapshot.modems.len(), 2);
    assert_eq!(snapshot.modems[0].state, LinkState::Connected);
    assert_eq!(snapshot.profiles.len(), 1);
}

#[tokio::test]
async fn without_networkmanager_it_says_so() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let (_commands, command_rx) = mpsc::channel(8);
    let (tx, mut updates) = mpsc::channel(8);
    let nm = NetworkManager::new(bus.connect().await);
    tokio::spawn(watch(nm, command_rx, Outbox::new(ID, tx), LONG));
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    let message = update.message.downcast::<Message>().unwrap();
    assert!(matches!(
        *message,
        Message::Snapshot(Err(Failure::Unavailable))
    ));
}

#[tokio::test]
async fn a_command_is_answered_with_its_result_and_reading_a_profile_with_it() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.next().await;
    let disconnect = Command::Disconnect {
        device: "/nope".into(),
    };
    job.commands.send(disconnect).await.unwrap();
    loop {
        if let Message::Done(result) = job.next().await {
            assert!(result.is_err(), "a path outside NetworkManager is refused");
            break;
        }
    }
    job.commands
        .send(Command::Load {
            path: GSM_PROFILE.into(),
        })
        .await
        .unwrap();
    loop {
        if let Message::Loaded(result) = job.next().await {
            assert_eq!(result.unwrap().apn, "orange.es");
            break;
        }
    }
    job.commands
        .send(Command::Load {
            path: "/org/bluez/hci0".into(),
        })
        .await
        .unwrap();
    loop {
        if let Message::Loaded(result) = job.next().await {
            assert!(result.is_err(), "a failed read is told as a failed reading");
            break;
        }
    }
}

#[tokio::test]
async fn it_reads_again_when_the_refresh_time_comes() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, Duration::from_millis(50)).await;
    job.next().await;
    assert!(matches!(job.next().await, Message::Snapshot(Ok(_))));
}
