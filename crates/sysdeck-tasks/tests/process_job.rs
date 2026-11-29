//! Integration test: the process job against a fake `ProcessSource` whose process
//! burns more CPU on every reading.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use sysdeck_core::host::process::{ProcessSnapshot, ProcessSource, ProcessUsage, RawProcess};
use sysdeck_panel::{Outbox, Update};
use sysdeck_tasks::{ID, Message, job};
use tokio::{sync::mpsc, time::timeout};

const WAIT: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_millis(10);

/// One core. Each reading adds 100 machine ticks, 40 of them used by process 1.
struct Ticking(AtomicU64);

impl ProcessSource for Ticking {
    fn snapshot(&self) -> Result<ProcessSnapshot, String> {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        Ok(ProcessSnapshot {
            processes: vec![RawProcess {
                pid: 1,
                cpu_ticks: 40 * n,
                ..RawProcess::default()
            }],
            machine_ticks: 100 * n,
            cores: 1,
        })
    }
}

struct Broken;

impl ProcessSource for Broken {
    fn snapshot(&self) -> Result<ProcessSnapshot, String> {
        Err("no proc".into())
    }
}

async fn next(rx: &mut mpsc::Receiver<Update>) -> Result<Vec<ProcessUsage>, String> {
    let update = timeout(WAIT, rx.recv()).await.expect("timed out").unwrap();
    assert_eq!(update.panel, ID);
    let Message::Processes(result) = *update
        .message
        .downcast::<Message>()
        .expect("a tasks message")
    else {
        panic!("the process job sent something else");
    };
    result
}

#[tokio::test]
async fn the_first_reading_has_no_percentage_and_the_next_one_does() {
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_processes(
        Ticking(AtomicU64::new(1)),
        Outbox::new(ID, tx),
        EVERY,
    ));

    assert_eq!(next(&mut rx).await.unwrap()[0].cpu_percent, None);
    assert_eq!(next(&mut rx).await.unwrap()[0].cpu_percent, Some(40.0));
}

#[tokio::test]
async fn a_failed_reading_is_reported_and_reading_goes_on() {
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_processes(Broken, Outbox::new(ID, tx), EVERY));

    assert_eq!(next(&mut rx).await.unwrap_err(), "no proc");
    assert_eq!(next(&mut rx).await.unwrap_err(), "no proc");
}

#[tokio::test]
async fn the_job_stops_when_the_ui_is_gone() {
    let (tx, mut rx) = mpsc::channel(16);
    let task = tokio::spawn(job::watch_processes(Broken, Outbox::new(ID, tx), EVERY));

    next(&mut rx).await.unwrap_err();
    drop(rx);
    timeout(WAIT, task)
        .await
        .expect("the job did not stop")
        .unwrap();
}
