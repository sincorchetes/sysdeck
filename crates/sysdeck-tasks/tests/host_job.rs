//! Integration test: the machine job against a fake `HostSource` whose cores burn
//! more CPU on every reading.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use sysdeck_core::host::{CpuTimes, HostSnapshot, HostSource, HostUsage};
use sysdeck_panel::{Outbox, Update};
use sysdeck_tasks::{ID, Message, job};
use tokio::{sync::mpsc, time::timeout};

const WAIT: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_millis(10);

/// Each reading adds 100 ticks, 25 of them busy.
struct Ticking(AtomicU64);

impl HostSource for Ticking {
    fn snapshot(&self) -> Result<HostSnapshot, String> {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        Ok(HostSnapshot {
            cores: vec![CpuTimes {
                busy: 25 * n,
                total: 100 * n,
            }],
            ..HostSnapshot::default()
        })
    }
}

struct Broken;

impl HostSource for Broken {
    fn snapshot(&self) -> Result<HostSnapshot, String> {
        Err("no proc".into())
    }
}

async fn next_host(rx: &mut mpsc::Receiver<Update>) -> Result<HostUsage, String> {
    let update = timeout(WAIT, rx.recv()).await.expect("timed out").unwrap();
    assert_eq!(update.panel, ID);
    let Message::Host(result) = *update
        .message
        .downcast::<Message>()
        .expect("a tasks message")
    else {
        panic!("the machine job sent something else");
    };
    result
}

#[tokio::test]
async fn the_first_reading_has_no_percentage_and_the_next_one_does() {
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_host(
        Ticking(AtomicU64::new(1)),
        Outbox::new(ID, tx),
        EVERY,
    ));

    assert_eq!(next_host(&mut rx).await.unwrap().cores, [None]);
    assert_eq!(next_host(&mut rx).await.unwrap().cores, [Some(25.0)]);
}

#[tokio::test]
async fn a_failed_reading_is_reported_and_reading_goes_on() {
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_host(Broken, Outbox::new(ID, tx), EVERY));

    assert_eq!(next_host(&mut rx).await.unwrap_err(), "no proc");
    assert_eq!(next_host(&mut rx).await.unwrap_err(), "no proc");
}

#[tokio::test]
async fn the_job_stops_when_the_ui_is_gone() {
    let (tx, mut rx) = mpsc::channel(16);
    let task = tokio::spawn(job::watch_host(Broken, Outbox::new(ID, tx), EVERY));

    next_host(&mut rx).await.unwrap_err();
    drop(rx);
    timeout(WAIT, task)
        .await
        .expect("the job did not stop")
        .unwrap();
}
