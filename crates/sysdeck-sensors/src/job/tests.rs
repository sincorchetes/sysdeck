use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use futures_util::future::BoxFuture;
use sysdeck_panel::Update;
use tokio::time::timeout;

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
            fans: vec![],
            scheduler: None,
            sleeping: vec![],
            cards: vec![],
        }
    }
}

/// Fans that record what they are asked, and can refuse to be held again.
#[derive(Default)]
struct Fans {
    calls: Mutex<Vec<String>>,
    refuse_renewal: AtomicBool,
}

impl Controls for Fans {
    fn set(&self, fan: &str, percent: u8, interactive: bool) -> BoxFuture<'_, Result<(), String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("set {fan} {percent} {interactive}"));
        let refuse = !interactive && self.refuse_renewal.load(Ordering::Relaxed);
        Box::pin(async move {
            if refuse {
                Err("the machine is too hot".into())
            } else {
                Ok(())
            }
        })
    }

    fn release(&self, fan: &str) -> BoxFuture<'_, Result<(), String>> {
        self.calls.lock().unwrap().push(format!("release {fan}"));
        Box::pin(async { Ok(()) })
    }

    fn limit(&self, card: &str, watts: u32) -> BoxFuture<'_, Result<(), String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("limit {card} {watts}"));
        Box::pin(async { Ok(()) })
    }

    fn unlimit(&self, card: &str) -> BoxFuture<'_, Result<(), String>> {
        self.calls.lock().unwrap().push(format!("unlimit {card}"));
        Box::pin(async { Ok(()) })
    }
}

struct Running {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
    fans: Arc<Fans>,
}

impl Running {
    fn start(renew: Duration) -> Self {
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, updates) = mpsc::channel(256);
        let fans = Arc::new(Fans::default());
        let source: Arc<dyn Source> = Arc::new(Counting(AtomicUsize::new(0)));
        tokio::spawn(run(
            source,
            fans.clone(),
            command_rx,
            Outbox::new(ID, tx),
            Duration::from_millis(20),
            renew,
        ));
        Self {
            commands,
            updates,
            fans,
        }
    }

    async fn next(&mut self) -> Message {
        let update = timeout(Duration::from_secs(5), self.updates.recv())
            .await
            .unwrap()
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    }

    /// The next message that is not a reading.
    async fn answer(&mut self) -> Result<(), String> {
        loop {
            if let Message::Done(result) = self.next().await {
                return result;
            }
        }
    }

    fn calls(&self) -> Vec<String> {
        self.fans.calls.lock().unwrap().clone()
    }
}

const SLOW: Duration = Duration::from_secs(3600);

#[tokio::test]
async fn the_sensors_are_read_at_once_and_again_every_time() {
    let mut running = Running::start(SLOW);
    let Message::Snapshot(first) = running.next().await else {
        panic!("a reading")
    };
    let Message::Snapshot(second) = running.next().await else {
        panic!("a reading")
    };
    assert_eq!(
        (first.sensors[0].value, second.sensors[0].value),
        (0.0, 1.0)
    );
}

#[tokio::test]
async fn a_speed_is_asked_of_the_service_as_a_key_press_and_the_answer_comes_back() {
    let mut running = Running::start(SLOW);
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    assert_eq!(running.calls(), ["set f1 60 true"]);
}

#[tokio::test]
async fn a_held_fan_is_asked_for_again_without_prompting_so_the_lease_does_not_end() {
    let mut running = Running::start(Duration::from_millis(40));
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    for _ in 0..50 {
        if running.calls().iter().any(|c| c == "set f1 60 false") {
            return;
        }
        running.next().await;
    }
    panic!("the fan was not asked for again: {:?}", running.calls());
}

#[tokio::test]
async fn a_hold_that_cannot_be_renewed_is_told_and_not_asked_for_again() {
    let mut running = Running::start(Duration::from_millis(40));
    running.fans.refuse_renewal.store(true, Ordering::Relaxed);
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    assert_eq!(running.answer().await, Err("the machine is too hot".into()));
    let before = running.calls().len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(running.calls().len(), before, "it gave up");
}

#[tokio::test]
async fn giving_a_fan_back_stops_the_renewals() {
    let mut running = Running::start(Duration::from_millis(40));
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    running
        .commands
        .send(Command::Release { fan: "f1".into() })
        .await
        .unwrap();
    running.answer().await.unwrap();
    let before = running.calls().len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(running.calls().len(), before);
    assert!(running.calls().contains(&"release f1".to_owned()));
}

#[tokio::test]
async fn the_job_ends_when_the_panel_or_the_ui_is_gone() {
    let (commands, command_rx) = mpsc::channel(1);
    let (tx, updates) = mpsc::channel(256);
    let source: Arc<dyn Source> = Arc::new(Counting(AtomicUsize::new(0)));
    let task = tokio::spawn(run(
        source,
        Arc::new(Fans::default()),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_millis(10),
        SLOW,
    ));
    drop(commands);
    assert!(timeout(Duration::from_secs(5), task).await.is_ok());
    drop(updates);
}

/// A source whose temperature is set by the test.
struct Hot(Mutex<f64>);

impl Source for Hot {
    fn read(&self) -> Snapshot {
        Snapshot {
            sensors: vec![Sensor {
                id: "t".into(),
                chip: "c".into(),
                label: "t".into(),
                kind: Kind::Temperature,
                value: *self.0.lock().unwrap(),
                high: None,
                critical: None,
            }],
            fans: vec![],
            scheduler: None,
            sleeping: vec![],
            cards: vec![],
        }
    }
}

fn running_hot(degrees: f64) -> (Running, Arc<Hot>) {
    let (commands, command_rx) = mpsc::channel(8);
    let (tx, updates) = mpsc::channel(256);
    let fans = Arc::new(Fans::default());
    let source = Arc::new(Hot(Mutex::new(degrees)));
    let reader: Arc<dyn Source> = source.clone();
    tokio::spawn(run(
        reader,
        fans.clone(),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_millis(20),
        SLOW,
    ));
    (
        Running {
            commands,
            updates,
            fans,
        },
        source,
    )
}

#[tokio::test]
async fn a_curve_sets_the_speed_for_the_temperature_with_a_key_press_and_follows_it_quietly() {
    let (mut running, source) = running_hot(60.0);
    // Let a reading come, so that a temperature is known.
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "balanced".into(),
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    assert_eq!(
        running.calls()[0],
        "set f1 55 true",
        "{:?}",
        running.calls()
    );
    *source.0.lock().unwrap() = 75.0;
    for _ in 0..100 {
        if running.calls().iter().any(|c| c == "set f1 85 false") {
            return;
        }
        running.next().await;
    }
    panic!(
        "the fan did not follow the temperature: {:?}",
        running.calls()
    );
}

#[tokio::test]
async fn the_job_says_which_fans_follow_which_curve_and_a_speed_or_a_release_ends_it() {
    let (mut running, _) = running_hot(50.0);
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "quiet".into(),
        })
        .await
        .unwrap();
    loop {
        if let Message::Following(now) = running.next().await {
            assert_eq!(now, [("f1".to_owned(), "quiet".to_owned())]);
            break;
        }
    }
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 70,
        })
        .await
        .unwrap();
    loop {
        if let Message::Following(now) = running.next().await {
            assert!(now.is_empty(), "a speed by hand ends the curve");
            break;
        }
    }
}

#[tokio::test]
async fn a_curve_that_is_not_one_of_ours_or_with_no_temperature_known_is_refused() {
    let (commands, command_rx) = mpsc::channel(8);
    let (tx, updates) = mpsc::channel(256);
    let fans = Arc::new(Fans::default());
    let source: Arc<dyn Source> = Arc::new(Counting(AtomicUsize::new(0)));
    tokio::spawn(run(
        source,
        fans.clone(),
        command_rx,
        Outbox::new(ID, tx),
        SLOW,
        SLOW,
    ));
    let mut running = Running {
        commands,
        updates,
        fans,
    };
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "turbo".into(),
        })
        .await
        .unwrap();
    assert!(running.answer().await.unwrap_err().contains("not a curve"));
    assert!(running.calls().is_empty());
}

#[tokio::test]
async fn a_curve_whose_speed_cannot_be_asked_for_any_more_is_given_up_and_told() {
    let (mut running, source) = running_hot(50.0);
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "balanced".into(),
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    running.fans.refuse_renewal.store(true, Ordering::Relaxed);
    *source.0.lock().unwrap() = 80.0;
    let (mut told, mut ended) = (false, false);
    for _ in 0..100 {
        match running.next().await {
            Message::Done(Err(reason)) => {
                assert_eq!(reason, "the machine is too hot");
                told = true;
            }
            Message::Following(now) if now.is_empty() => ended = true,
            _ => {}
        }
        if told && ended {
            break;
        }
    }
    assert!(told && ended, "it was told and it stopped following");
}

#[tokio::test]
async fn a_limit_is_asked_from_the_key_press_and_never_asked_again() {
    let mut running = Running::start(Duration::from_millis(40));
    running
        .commands
        .send(Command::Limit {
            card: "0000:03:00.0".into(),
            watts: 150,
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    running
        .commands
        .send(Command::Unlimit {
            card: "0000:03:00.0".into(),
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        running.calls(),
        ["limit 0000:03:00.0 150", "unlimit 0000:03:00.0"],
        "a limit has no lease to renew"
    );
}
