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

mod curve;
mod fan;
mod limit;
