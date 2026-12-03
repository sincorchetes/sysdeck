use std::{fs, time::Duration};

use sysdeck_panel::Update;
use tokio::time::timeout;

use super::*;
use crate::{fake::Fake, model::Subsystem};

const WAIT: Duration = Duration::from_secs(5);

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    *update.message.downcast::<Message>().unwrap()
}

fn machine(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("sysdeck-display-job-{name}-{}", std::process::id()));
    let dir = root.join("sys/class/backlight/intel_backlight");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("brightness"), "48000\n").unwrap();
    fs::write(dir.join("max_brightness"), "96000\n").unwrap();
    root
}

fn start(
    name: &str,
    fake: &Fake,
    connection: zbus::Connection,
) -> (mpsc::Sender<Command>, mpsc::Receiver<Update>, PathBuf) {
    let _ = fake;
    let root = machine(name);
    let (commands, command_rx) = mpsc::channel(4);
    let (tx, updates) = mpsc::channel(32);
    tokio::spawn(watch(
        root.clone(),
        Logind::new(connection),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_secs(60),
    ));
    (commands, updates, root)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lights_are_reported_and_a_change_is_done_and_then_read_again() {
    let fake = Fake::start(false).await;
    let (commands, mut updates, root) = start("set", &fake, fake.client().await);
    let Message::Devices(first) = next(&mut updates).await else {
        panic!("lights expected");
    };
    assert_eq!(first[0].value, 48000);
    commands
        .send(Command::Set {
            subsystem: Subsystem::Backlight,
            name: "intel_backlight".into(),
            value: 52800,
        })
        .await
        .unwrap();
    fs::write(
        root.join("sys/class/backlight/intel_backlight/brightness"),
        "52800\n",
    )
    .unwrap();
    let (mut done, mut reread) = (false, false);
    while !(done && reread) {
        match next(&mut updates).await {
            Message::Done(r) => {
                assert_eq!(r, Ok(()));
                done = true;
            }
            Message::Devices(d) if done => reread = d[0].value == 52800,
            _ => {}
        }
    }
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["backlight intel_backlight 52800 true"]
    );
    let _ = fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_is_told_and_the_job_goes_on() {
    let fake = Fake::start(true).await;
    let (commands, mut updates, root) = start("refuse", &fake, fake.client().await);
    let _ = next(&mut updates).await;
    commands
        .send(Command::Set {
            subsystem: Subsystem::Backlight,
            name: "intel_backlight".into(),
            value: 1000,
        })
        .await
        .unwrap();
    loop {
        if let Message::Done(r) = next(&mut updates).await {
            assert_eq!(r, Err("Session is not active".to_owned()));
            break;
        }
    }
    commands.send(Command::Refresh).await.unwrap();
    assert!(matches!(next(&mut updates).await, Message::Devices(_)));
    let _ = fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_ends_when_the_panel_is_gone() {
    let fake = Fake::start(false).await;
    let (commands, updates, root) = start("ends", &fake, fake.client().await);
    drop(commands);
    drop(updates);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let _ = fs::remove_dir_all(root);
}
