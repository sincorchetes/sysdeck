use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;

const WAIT: Duration = Duration::from_secs(5);

async fn next(updates: &mut mpsc::Receiver<Update>) -> Info {
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    let Message::Info(info) = *update.message.downcast::<Message>().unwrap();
    info
}

fn machine(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("sysdeck-sysinfo-job-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("proc/sys/kernel")).unwrap();
    std::fs::write(root.join("proc/sys/kernel/osrelease"), "6.1.0\n").unwrap();
    root
}

#[tokio::test(flavor = "multi_thread")]
async fn the_machine_is_read_at_once_and_again_for_each_request() {
    let root = machine("reads");
    let (requests, request_rx) = mpsc::channel(1);
    let (tx, mut updates) = mpsc::channel(8);
    tokio::spawn(watch(root.clone(), request_rx, Outbox::new(ID, tx)));
    assert_eq!(next(&mut updates).await.kernel, "6.1.0");
    std::fs::write(root.join("proc/sys/kernel/osrelease"), "6.2.0\n").unwrap();
    requests.send(()).await.unwrap();
    assert_eq!(next(&mut updates).await.kernel, "6.2.0");
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_ends_when_the_panel_is_gone() {
    let root = machine("ends");
    let (requests, request_rx) = mpsc::channel(1);
    let (tx, updates) = mpsc::channel(8);
    let task = tokio::spawn(watch(root.clone(), request_rx, Outbox::new(ID, tx)));
    drop(requests);
    drop(updates);
    assert!(timeout(WAIT, task).await.is_ok());
    let _ = std::fs::remove_dir_all(root);
}
