use std::sync::atomic::{AtomicUsize, Ordering};

use sysdeck_panel::Update;

use super::*;
use crate::event::Kind;

/// A machine with the given status and events; it counts how often the journal was read.
pub struct Fake {
    pub status: Status,
    pub events: Result<Vec<Event>, Trouble>,
    pub reads: AtomicUsize,
}

impl Fake {
    pub fn new(mac: Mac, events: Result<Vec<Event>, Trouble>) -> Self {
        Self {
            status: Status {
                mac,
                ..Status::default()
            },
            events,
            reads: AtomicUsize::new(0),
        }
    }
}

impl Source for Fake {
    fn status(&self) -> Status {
        self.status.clone()
    }

    fn events(&self) -> Result<Vec<Event>, Trouble> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.events.clone()
    }
}

pub fn event(comm: &str, kind: Kind, time: u64) -> Event {
    Event {
        time,
        kind,
        subject: "app-brave".into(),
        action: "open".into(),
        object: "/etc/shadow".into(),
        comm: comm.into(),
        pid: Some(7),
        message: format!("apparmor=\"DENIED\" comm=\"{comm}\""),
    }
}

async fn answer(fake: Arc<Fake>) -> Reading {
    let (asks, waiting) = mpsc::channel(1);
    let (tx, mut updates) = mpsc::channel::<Update>(4);
    tokio::spawn(job(fake, waiting).into_future(tx));
    asks.send(()).await.unwrap();
    *updates
        .recv()
        .await
        .unwrap()
        .message
        .downcast::<Reading>()
        .unwrap()
}

#[tokio::test]
async fn each_ask_is_answered_with_the_status_and_the_events() {
    let fake = Arc::new(Fake::new(
        Mac::AppArmor,
        Ok(vec![event("brave", Kind::Denied, 5)]),
    ));
    let reading = answer(fake).await;
    assert_eq!(reading.status.mac, Mac::AppArmor);
    assert_eq!(reading.events.unwrap().len(), 1);
}

#[tokio::test]
async fn a_machine_without_access_control_never_has_its_journal_read() {
    let fake = Arc::new(Fake::new(Mac::None, Ok(vec![event("x", Kind::Denied, 1)])));
    let reading = answer(Arc::clone(&fake)).await;
    assert!(reading.events.unwrap().is_empty());
    assert_eq!(fake.reads.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn a_journal_that_cannot_be_read_is_reported_not_raised() {
    let fake = Arc::new(Fake::new(Mac::AppArmor, Err(Trouble::Unreadable)));
    assert_eq!(answer(fake).await.events, Err(Trouble::Unreadable));
}

#[tokio::test]
async fn the_job_ends_when_the_panel_is_gone() {
    let (asks, waiting) = mpsc::channel(1);
    let (tx, _updates) = mpsc::channel::<Update>(1);
    let fake = Arc::new(Fake::new(Mac::None, Ok(vec![])));
    let done = tokio::spawn(job(fake, waiting).into_future(tx));
    drop(asks);
    done.await.unwrap();
}
