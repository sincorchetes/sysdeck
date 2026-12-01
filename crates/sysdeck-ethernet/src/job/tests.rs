use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::{
    fake::{ETH0, Fake},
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

    /// The next result of a command, skipping the readings.
    async fn done(&mut self) -> Result<(), String> {
        loop {
            if let Message::Done(result) = self.next().await {
                return result;
            }
        }
    }

    /// The next reading that has `wanted` in it, skipping the ones before.
    async fn snapshot_where(&mut self, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
        loop {
            if let Message::Snapshot(Ok(snapshot)) = self.next().await
                && wanted(&snapshot)
            {
                return snapshot;
            }
        }
    }
}

#[tokio::test]
async fn the_first_thing_it_says_is_the_state() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    let Message::Snapshot(Ok(snapshot)) = job.next().await else {
        panic!("expected a reading");
    };
    assert_eq!(snapshot.links.len(), 2);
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

fn disconnect(interface: &str) -> Command {
    Command::Disconnect {
        interface: interface.into(),
    }
}

fn connected(snapshot: &Snapshot) -> bool {
    snapshot
        .links
        .iter()
        .any(|l| l.state == LinkState::Connected)
}

#[tokio::test]
async fn a_change_made_by_someone_else_is_read_again() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.snapshot_where(connected).await;
    let outsider = NetworkManager::new(fake.bus.connect().await);
    outsider.run(&disconnect(ETH0)).await.unwrap();
    job.snapshot_where(|s| !connected(s)).await;
}

#[tokio::test]
async fn a_command_is_carried_out_and_its_result_reported() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.snapshot_where(connected).await;
    job.commands.send(disconnect(ETH0)).await.unwrap();
    assert_eq!(job.done().await, Ok(()));
    assert_eq!(fake.log(), ["Disconnect"]);
}

#[tokio::test]
async fn a_command_that_fails_reports_the_reason() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.commands
        .send(disconnect("/org/bluez/hci0"))
        .await
        .unwrap();
    let error = job.done().await.unwrap_err();
    assert!(error.contains("not a NetworkManager object"));
}

#[tokio::test]
async fn the_state_is_read_again_by_itself_after_the_refresh_time() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, Duration::from_millis(50)).await;
    for _ in 0..3 {
        assert!(matches!(job.next().await, Message::Snapshot(Ok(_))));
    }
}

#[tokio::test]
async fn the_job_ends_when_the_panel_is_gone() {
    let fake = Fake::start().await;
    let (commands, command_rx) = mpsc::channel(8);
    let (tx, _updates) = mpsc::channel(32);
    let nm = NetworkManager::new(fake.bus.connect().await);
    let task = tokio::spawn(watch(nm, command_rx, Outbox::new(ID, tx), LONG));
    drop(commands);
    timeout(WAIT, task).await.expect("the job ends").unwrap();
}

#[tokio::test]
async fn the_settings_of_a_profile_are_read_and_sent_as_such() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    let load = Command::Load {
        profile: crate::fake::PROFILE.into(),
    };
    job.commands.send(load).await.unwrap();
    loop {
        if let Message::Loaded(result) = job.next().await {
            assert_eq!(result, Ok(sysdeck_core::netconf::Ipv4Settings::default()));
            return;
        }
    }
}

#[tokio::test]
async fn settings_that_cannot_be_read_are_sent_as_a_failed_reading() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    let load = Command::Load {
        profile: "/org/bluez/hci0".into(),
    };
    job.commands.send(load).await.unwrap();
    loop {
        if let Message::Loaded(result) = job.next().await {
            assert!(result.is_err());
            return;
        }
    }
}
