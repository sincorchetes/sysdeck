//! Asking the service of the system: **only `Summary`**, and only what it would say is an answer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use sysdeck_backup_watch::ask::{OnBus, Summaries};
use sysdeck_core::backups::{
    BACKUPS_NAME, BACKUPS_PATH,
    summary::{Health, Summary, Wire},
};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, interface};

/// A service of the system that says what it is told and writes down every method it is asked.
struct Backups {
    answer: Mutex<Wire>,
    asked: Arc<Mutex<Vec<&'static str>>>,
    slow: Duration,
}

#[interface(name = "org.sysdeck.Backups1")]
impl Backups {
    async fn summary(&self) -> Wire {
        self.asked.lock().unwrap().push("Summary");
        // zbus runs this on an executor of its own, which has no clock of Tokio.
        std::thread::sleep(self.slow);
        *self.answer.lock().unwrap()
    }

    async fn status(&self, _interactive: bool) -> Vec<String> {
        self.asked.lock().unwrap().push("Status");
        Vec::new()
    }

    async fn run_now(&self, _volume: String, _interactive: bool) -> String {
        self.asked.lock().unwrap().push("RunNow");
        String::new()
    }
}

fn said() -> Summary {
    Summary {
        health: Health::Warn,
        late: 1,
        oldest_good_seconds: Some(7200),
        sources: 2,
        ..Summary::default()
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    asked: Arc<Mutex<Vec<&'static str>>>,
}

async fn rig(answer: Wire, slow: Duration) -> Rig {
    let bus = PrivateBus::start();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let server = bus
        .builder()
        .name(BACKUPS_NAME)
        .serve_at(
            BACKUPS_PATH,
            Backups {
                answer: Mutex::new(answer),
                asked: asked.clone(),
                slow,
            },
        )
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
        _bus: bus,
        _server: server,
        client,
        asked,
    }
}

fn over(client: &Connection) -> OnBus {
    let client = client.clone();
    OnBus::connecting(Arc::new(move || {
        let client = client.clone();
        Box::pin(async move { Some(client) })
    }))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_summary_is_asked_and_read_and_no_other_method_of_the_service_is_ever_called() {
    let rig = rig(said().to_wire(), Duration::ZERO).await;
    let on = over(&rig.client);
    for _ in 0..3 {
        assert_eq!(on.summary().await, Some(said()));
    }
    assert_eq!(
        *rig.asked.lock().unwrap(),
        ["Summary", "Summary", "Summary"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_service_would_never_say_is_no_answer() {
    let mut wire = said().to_wire();
    wire.0 = 9;
    let rig = rig(wire, Duration::ZERO).await;
    assert_eq!(over(&rig.client).summary().await, None);
    let mut over_the_most = said().to_wire();
    over_the_most.4 = 1000;
    let rig = self::rig(over_the_most, Duration::ZERO).await;
    assert_eq!(over(&rig.client).summary().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_not_there_is_no_answer_and_a_slow_one_is_waited_for() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    assert_eq!(over(&client).summary().await, None);
    let rig = rig(said().to_wire(), Duration::from_millis(400)).await;
    assert_eq!(over(&rig.client).summary().await, Some(said()));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_connection_is_made_when_first_needed_and_again_after_a_failure() {
    let rig = rig(said().to_wire(), Duration::ZERO).await;
    let made = Arc::new(AtomicU32::new(0));
    let connected = {
        let (client, made) = (rig.client.clone(), made.clone());
        Arc::new(move || {
            let (client, made) = (client.clone(), made.clone());
            Box::pin(async move {
                made.fetch_add(1, Ordering::Relaxed);
                Some(client)
            }) as _
        })
    };
    let on = OnBus::connecting(connected);
    assert_eq!(made.load(Ordering::Relaxed), 0, "not until it is needed");
    on.summary().await;
    on.summary().await;
    assert_eq!(made.load(Ordering::Relaxed), 1, "kept while it works");
    // The bus was away: nothing is made, nothing answers, and the next time it is tried again.
    let gone = Arc::new(AtomicU32::new(0));
    let none = {
        let gone = gone.clone();
        Arc::new(move || {
            let gone = gone.clone();
            Box::pin(async move {
                gone.fetch_add(1, Ordering::Relaxed);
                None::<Connection>
            }) as _
        })
    };
    let away = OnBus::connecting(none);
    assert_eq!(away.summary().await, None);
    assert_eq!(away.summary().await, None);
    assert_eq!(gone.load(Ordering::Relaxed), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_fails_is_let_go_and_made_again() {
    let rig = rig(said().to_wire(), Duration::ZERO).await;
    let other = PrivateBus::start();
    let wrong = other.connect().await;
    let right = rig.client.clone();
    let made = Arc::new(AtomicU32::new(0));
    let connect = {
        let made = made.clone();
        Arc::new(move || {
            let n = made.fetch_add(1, Ordering::Relaxed);
            let connection = if n == 0 { wrong.clone() } else { right.clone() };
            Box::pin(async move { Some(connection) }) as _
        })
    };
    let on = OnBus::connecting(connect);
    assert_eq!(on.summary().await, None, "the first has no such service");
    assert_eq!(on.summary().await, Some(said()), "so another is made");
    assert_eq!(made.load(Ordering::Relaxed), 2);
}
