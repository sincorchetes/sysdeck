use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::model::{Kind, Sensor};

struct Counting(AtomicUsize);

impl Source for Counting {
    fn read(&self) -> Snapshot {
        let n = self.0.fetch_add(1, Ordering::Relaxed);
        Snapshot {
            sensors: vec![Sensor {
                id: "a".into(),
                chip: "c".into(),
                label: "l".into(),
                kind: Kind::Temperature,
                value: n as f64,
                high: None,
                critical: None,
            }],
            scheduler: None,
        }
    }
}

async fn next(updates: &mut mpsc::Receiver<Update>) -> Snapshot {
    let update = timeout(Duration::from_secs(5), updates.recv())
        .await
        .unwrap()
        .unwrap();
    let Message::Snapshot(snapshot) = *update.message.downcast::<Message>().unwrap();
    snapshot
}

#[tokio::test]
async fn the_sensors_are_read_at_once_and_again_every_time() {
    let (tx, mut updates) = mpsc::channel(8);
    tokio::spawn(sample(
        Arc::new(Counting(AtomicUsize::new(0))),
        Outbox::new(ID, tx),
        Duration::from_millis(20),
    ));
    assert_eq!(next(&mut updates).await.sensors[0].value, 0.0);
    assert_eq!(next(&mut updates).await.sensors[0].value, 1.0);
}

#[tokio::test]
async fn the_job_ends_when_the_ui_is_gone() {
    let (tx, updates) = mpsc::channel(1);
    let task = tokio::spawn(sample(
        Arc::new(Counting(AtomicUsize::new(0))),
        Outbox::new(ID, tx),
        Duration::from_millis(10),
    ));
    drop(updates);
    assert!(timeout(Duration::from_secs(5), task).await.is_ok());
}
