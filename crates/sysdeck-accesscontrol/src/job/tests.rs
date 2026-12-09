use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use sysdeck_panel::Update;

use super::*;
use crate::{event::Kind, switch::Answer};

/// A machine with the given status and events; it counts how often the journal was read.
pub struct Fake {
    pub status: Status,
    pub events: Result<Vec<Event>, Trouble>,
    pub reads: AtomicUsize,
    pub booleans: Vec<Boolean>,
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
            booleans: vec![],
        }
    }
}

impl Source for Fake {
    fn booleans(&self) -> Vec<Boolean> {
        self.booleans.clone()
    }

    fn status(&self) -> Status {
        self.status.clone()
    }

    fn events(&self) -> Result<Vec<Event>, Trouble> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.events.clone()
    }
}

/// A service that records what it was asked, and says yes or no.
#[derive(Default)]
pub struct FakeSwitch {
    pub asked: Mutex<Vec<(bool, bool)>>,
    pub booleans_asked: Mutex<Vec<(String, bool, bool)>>,
    pub refuse: bool,
}

impl Switch for FakeSwitch {
    fn set(&self, enforcing: bool, seen: bool) -> Answer<'_> {
        self.asked.lock().unwrap().push((enforcing, seen));
        let refuse = self.refuse;
        Box::pin(async move { if refuse { Err("no".into()) } else { Ok(()) } })
    }

    fn set_boolean<'a>(&'a self, name: &'a str, value: bool, seen: bool) -> Answer<'a> {
        self.booleans_asked
            .lock()
            .unwrap()
            .push((name.to_owned(), value, seen));
        let refuse = self.refuse;
        Box::pin(async move { if refuse { Err("no".into()) } else { Ok(()) } })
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

/// Starts the job with the fakes, sends the requests and gives what it answered, in order.
async fn answers(fake: Arc<Fake>, switch: Arc<FakeSwitch>, requests: &[Request]) -> Vec<Message> {
    let (asks, waiting) = mpsc::channel(4);
    let (tx, mut updates) = mpsc::channel::<Update>(8);
    tokio::spawn(job(fake, switch, waiting).into_future(tx));
    for request in requests {
        asks.send(request.clone()).await.unwrap();
    }
    drop(asks);
    let mut messages = Vec::new();
    while let Some(update) = updates.recv().await {
        messages.push(*update.message.downcast::<Message>().unwrap());
    }
    messages
}

fn plain(mac: Mac, events: Result<Vec<Event>, Trouble>) -> (Arc<Fake>, Arc<FakeSwitch>) {
    (Arc::new(Fake::new(mac, events)), Arc::default())
}

#[tokio::test]
async fn a_read_is_answered_with_the_status_and_the_events() {
    let (fake, switch) = plain(Mac::AppArmor, Ok(vec![event("brave", Kind::Denied, 5)]));
    let messages = answers(fake, Arc::clone(&switch), &[Request::Read]).await;
    let [Message::Read(reading)] = &messages[..] else {
        panic!("{messages:?}")
    };
    assert_eq!(reading.status.mac, Mac::AppArmor);
    assert_eq!(reading.events.as_ref().unwrap().len(), 1);
    assert!(switch.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_machine_without_access_control_never_has_its_journal_read() {
    let (fake, switch) = plain(Mac::None, Ok(vec![event("x", Kind::Denied, 1)]));
    let messages = answers(Arc::clone(&fake), switch, &[Request::Read]).await;
    let [Message::Read(reading)] = &messages[..] else {
        panic!("{messages:?}")
    };
    assert!(reading.events.as_ref().unwrap().is_empty());
    assert_eq!(fake.reads.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn a_journal_that_cannot_be_read_is_reported_not_raised() {
    let (fake, switch) = plain(Mac::AppArmor, Err(Trouble::Unreadable));
    let messages = answers(fake, switch, &[Request::Read]).await;
    let [Message::Read(reading)] = &messages[..] else {
        panic!("{messages:?}")
    };
    assert_eq!(reading.events, Err(Trouble::Unreadable));
}

#[tokio::test]
async fn a_change_asks_the_service_with_what_the_user_saw_and_is_followed_by_a_reading() {
    let (fake, switch) = plain(Mac::SeLinux { enforcing: false }, Ok(vec![]));
    let request = Request::SetMode {
        enforcing: false,
        seen: true,
    };
    let messages = answers(fake, Arc::clone(&switch), &[request]).await;
    assert!(matches!(
        &messages[..],
        [Message::Done(Ok(())), Message::Read(_)]
    ));
    assert_eq!(*switch.asked.lock().unwrap(), [(false, true)]);
}

#[tokio::test]
async fn a_refused_change_is_reported_and_the_machine_is_read_again_all_the_same() {
    let (fake, _) = plain(Mac::SeLinux { enforcing: true }, Ok(vec![]));
    let switch = Arc::new(FakeSwitch {
        refuse: true,
        ..FakeSwitch::default()
    });
    let request = Request::SetMode {
        enforcing: false,
        seen: true,
    };
    let messages = answers(fake, switch, &[request]).await;
    assert!(matches!(&messages[..], [Message::Done(Err(e)), Message::Read(_)] if e == "no"));
}

#[tokio::test]
async fn the_job_ends_when_the_panel_is_gone() {
    let (asks, waiting) = mpsc::channel(1);
    let (tx, _updates) = mpsc::channel::<Update>(1);
    let (fake, switch) = plain(Mac::None, Ok(vec![]));
    let done = tokio::spawn(job(fake, switch, waiting).into_future(tx));
    drop(asks);
    done.await.unwrap();
}
