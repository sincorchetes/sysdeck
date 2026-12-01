use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::{
    agent::{Answer, Ask},
    fake::{ADAPTER, Fake, NEW, SPEAKER},
};

const LONG: Duration = Duration::from_secs(60);
const WAIT: Duration = Duration::from_secs(5);

/// A job watching the fake, with the channel it takes commands from and the one it
/// reports on.
struct Watching {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
    task: tokio::task::JoinHandle<()>,
}

impl Watching {
    async fn start(fake: &Fake, refresh: Duration) -> Self {
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, updates) = mpsc::channel(32);
        let bluez = Bluez::new(fake.bus.connect().await);
        let out = Outbox::new(ID, tx);
        let task = tokio::spawn(watch(bluez, command_rx, out, refresh));
        Self {
            commands,
            updates,
            task,
        }
    }

    async fn next(&mut self) -> Message {
        let update = timeout(WAIT, self.updates.recv())
            .await
            .expect("a message")
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    }

    /// The next message, skipping the readings, which come in as many as BlueZ announces.
    async fn done(&mut self) -> Result<(), String> {
        loop {
            if let Message::Done(_, result) = self.next().await {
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

fn powered(snapshot: &Snapshot) -> bool {
    snapshot.adapter.as_ref().is_some_and(|a| a.powered)
}

#[tokio::test]
async fn the_first_thing_it_says_is_the_state() {
    let fake = Fake::start(None).await;
    let mut job = Watching::start(&fake, LONG).await;
    let Message::Snapshot(Ok(snapshot)) = job.next().await else {
        panic!("expected a reading");
    };
    assert_eq!(snapshot.devices.len(), 2);
}

#[tokio::test]
async fn without_bluez_it_says_so_and_keeps_waiting_for_it() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let (_commands, command_rx) = mpsc::channel(8);
    let (tx, mut updates) = mpsc::channel(8);
    let bluez = Bluez::new(bus.connect().await);
    tokio::spawn(watch(bluez, command_rx, Outbox::new(ID, tx), LONG));
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    let message = update.message.downcast::<Message>().unwrap();
    assert!(matches!(
        *message,
        Message::Snapshot(Err(Failure::Unavailable))
    ));
}

#[tokio::test]
async fn a_change_made_by_someone_else_is_read_again() {
    let fake = Fake::start(None).await;
    let mut job = Watching::start(&fake, LONG).await;
    job.snapshot_where(powered).await;
    let outsider = Bluez::new(fake.bus.connect().await);
    let off = Command::Power {
        adapter: ADAPTER.into(),
        on: false,
    };
    outsider.run(&off).await.unwrap();
    let after = job.snapshot_where(|s| !powered(s)).await;
    assert!(!powered(&after));
}

#[tokio::test]
async fn a_command_is_carried_out_and_its_result_reported() {
    let fake = Fake::start(None).await;
    let mut job = Watching::start(&fake, LONG).await;
    job.snapshot_where(powered).await;
    let connect = Command::Connect {
        device: SPEAKER.into(),
    };
    job.commands.send(connect).await.unwrap();
    assert_eq!(job.done().await, Ok(()));
    let connected = |s: &Snapshot| s.devices.iter().any(|d| d.connected);
    job.snapshot_where(connected).await;
}

#[tokio::test]
async fn a_command_that_fails_reports_the_reason() {
    let fake = Fake::start(Some("Page timeout")).await;
    let mut job = Watching::start(&fake, LONG).await;
    let connect = Command::Connect {
        device: SPEAKER.into(),
    };
    job.commands.send(connect).await.unwrap();
    assert_eq!(job.done().await, Err("Page timeout".to_owned()));
}

#[tokio::test]
async fn a_slow_command_does_not_hold_up_the_others() {
    let fake = Fake::start(None).await;
    let mut job = Watching::start(&fake, LONG).await;
    for command in [
        Command::Scan {
            adapter: ADAPTER.into(),
            on: true,
        },
        Command::Trust {
            device: SPEAKER.into(),
            on: true,
        },
    ] {
        job.commands.send(command).await.unwrap();
    }
    assert_eq!(job.done().await, Ok(()));
    assert_eq!(job.done().await, Ok(()));
}

#[tokio::test]
async fn it_reads_again_after_the_refresh_time_even_if_nothing_was_announced() {
    let fake = Fake::start(None).await;
    let mut job = Watching::start(&fake, Duration::from_millis(100)).await;
    job.next().await;
    assert!(matches!(job.next().await, Message::Snapshot(Ok(_))));
}

impl Watching {
    /// The next question BlueZ puts to the user, skipping the readings.
    async fn question(&mut self) -> Request {
        loop {
            if let Message::Ask(request) = self.next().await {
                return request;
            }
        }
    }
}

#[tokio::test]
async fn a_pairing_asks_the_user_through_the_job_and_leaves_the_device_paired_and_trusted() {
    let fake = Fake::start(None).await;
    let mut job = Watching::start(&fake, LONG).await;
    job.snapshot_where(powered).await;
    job.commands
        .send(Command::Pair { device: NEW.into() })
        .await
        .unwrap();
    let request = job.question().await;
    assert!(matches!(&request.ask, Ask::Confirm { passkey: 123_456, device } if device == NEW));
    request.reply.unwrap().send(Answer::Yes).unwrap();
    assert_eq!(job.done().await, Ok(()));
    let paired = |s: &Snapshot| {
        s.devices
            .iter()
            .any(|d| d.path == NEW && d.paired && d.trusted)
    };
    job.snapshot_where(paired).await;
}

#[tokio::test]
async fn a_pairing_the_user_refuses_is_reported_as_refused() {
    let fake = Fake::start(None).await;
    let mut job = Watching::start(&fake, LONG).await;
    job.commands
        .send(Command::Pair { device: NEW.into() })
        .await
        .unwrap();
    job.question()
        .await
        .reply
        .unwrap()
        .send(Answer::No)
        .unwrap();
    assert_eq!(job.done().await, Err("Authentication Rejected".to_owned()));
}

#[tokio::test]
async fn a_burst_of_changes_is_let_pass_and_forgotten_together() {
    let fake = Fake::start(None).await;
    let watcher = Bluez::new(fake.bus.connect().await);
    let mut changes = watcher.changes().await.unwrap();
    let outsider = Bluez::new(fake.bus.connect().await);
    for on in [true, false, true, false] {
        let trust = Command::Trust {
            device: SPEAKER.into(),
            on,
        };
        outsider.run(&trust).await.unwrap();
    }
    timeout(WAIT, changes.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    settle(&mut changes).await;
    assert!(
        changes.next().now_or_never().is_none(),
        "what came with the first change was dropped"
    );
}

#[tokio::test]
async fn it_ends_when_the_panel_stops_sending_commands() {
    let fake = Fake::start(None).await;
    let job = Watching::start(&fake, LONG).await;
    drop(job.commands);
    timeout(WAIT, job.task)
        .await
        .expect("the job ends")
        .unwrap();
}

#[tokio::test]
async fn it_ends_when_the_ui_is_gone() {
    let fake = Fake::start(None).await;
    let job = Watching::start(&fake, Duration::from_millis(50)).await;
    drop(job.updates);
    timeout(WAIT, job.task)
        .await
        .expect("the job ends")
        .unwrap();
}
