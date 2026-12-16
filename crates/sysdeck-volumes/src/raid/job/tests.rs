use std::sync::Mutex;

use futures_util::future::BoxFuture;
use sysdeck_panel::Update;
use tokio::time::timeout;

use super::*;
use crate::raid::storage::tests::world;

/// A storage that gives scripted readings and keeps what it was asked.
pub(crate) struct Fake {
    pub reads: Mutex<Vec<Result<Snapshot, Trouble>>>,
    pub asked: Mutex<Vec<Action>>,
    pub answer: Mutex<Result<(), Trouble>>,
    pub announce: bool,
}

impl Fake {
    pub(crate) fn new(reads: Vec<Result<Snapshot, Trouble>>) -> Arc<Self> {
        Arc::new(Self {
            reads: Mutex::new(reads),
            asked: Mutex::default(),
            answer: Mutex::new(Ok(())),
            announce: false,
        })
    }
}

impl Storage for Fake {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        let mut reads = self.reads.lock().unwrap();
        let next = if reads.len() > 1 {
            reads.remove(0)
        } else {
            reads[0].clone()
        };
        Box::pin(async move { next })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        self.asked.lock().unwrap().push(action);
        let answer = self.answer.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        let announce = self.announce;
        Box::pin(async move {
            if announce {
                let _ = events.send(()).await;
            }
            std::future::pending().await
        })
    }
}

const WAIT: Duration = Duration::from_secs(5);

struct Watching {
    commands: mpsc::Sender<Action>,
    updates: mpsc::Receiver<Update>,
}

impl Watching {
    fn start(storage: Arc<Fake>, refresh: Duration) -> Self {
        let (commands, command_rx) = mpsc::channel(4);
        let (tx, updates) = mpsc::channel(32);
        tokio::spawn(watch(storage, command_rx, Outbox::new("raid", tx), refresh));
        Self { commands, updates }
    }

    async fn next(&mut self) -> Message {
        let update = timeout(WAIT, self.updates.recv())
            .await
            .expect("a message")
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    }
}

#[tokio::test]
async fn the_first_thing_it_says_is_what_it_read() {
    let mut job = Watching::start(Fake::new(vec![Ok(world(true))]), Duration::from_secs(60));
    let Message::State(Ok(snapshot)) = job.next().await else {
        panic!("a reading was expected");
    };
    assert_eq!(snapshot.arrays.len(), 1);
}

#[tokio::test]
async fn what_cannot_be_read_is_said_as_it_is() {
    let mut job = Watching::start(
        Fake::new(vec![Err(Trouble::NoService)]),
        Duration::from_secs(60),
    );
    assert!(matches!(
        job.next().await,
        Message::State(Err(Trouble::NoService))
    ));
}

#[tokio::test]
async fn a_command_is_carried_out_and_the_result_and_a_new_reading_follow() {
    let storage = Fake::new(vec![Ok(world(true)), Ok(world(false))]);
    let mut job = Watching::start(Arc::clone(&storage), Duration::from_secs(60));
    assert!(matches!(job.next().await, Message::State(Ok(_))));
    job.commands
        .send(Action::Stop { array: "a".into() })
        .await
        .unwrap();
    assert!(matches!(job.next().await, Message::Done(Ok(()))));
    let Message::State(Ok(after)) = job.next().await else {
        panic!("a new reading was expected");
    };
    assert!(!after.arrays[0].running);
    assert_eq!(
        *storage.asked.lock().unwrap(),
        [Action::Stop { array: "a".into() }]
    );
}

#[tokio::test]
async fn a_command_that_fails_says_why() {
    let storage = Fake::new(vec![Ok(world(true))]);
    *storage.answer.lock().unwrap() = Err(Trouble::other("not allowed"));
    let mut job = Watching::start(storage, Duration::from_secs(60));
    job.next().await;
    job.commands
        .send(Action::Start { array: "a".into() })
        .await
        .unwrap();
    assert!(
        matches!(job.next().await, Message::Done(Err(Trouble::Other(t))) if t == "not allowed")
    );
}

#[tokio::test]
async fn a_change_that_is_announced_is_read_again_by_itself() {
    let storage = Arc::new(Fake {
        announce: true,
        ..Arc::try_unwrap(Fake::new(vec![Ok(world(false)), Ok(world(true))]))
            .ok()
            .unwrap()
    });
    let mut job = Watching::start(storage, Duration::from_secs(60));
    assert!(matches!(job.next().await, Message::State(Ok(s)) if !s.arrays[0].running));
    assert!(matches!(job.next().await, Message::State(Ok(s)) if s.arrays[0].running));
}

#[tokio::test]
async fn it_reads_again_after_the_refresh_time() {
    let mut job = Watching::start(Fake::new(vec![Ok(world(true))]), Duration::from_millis(50));
    job.next().await;
    assert!(matches!(job.next().await, Message::State(Ok(_))));
}

#[test]
fn an_array_that_is_working_is_read_sooner() {
    assert!(!working(&Ok(world(true))));
    let mut busy = world(true);
    busy.arrays[0].sync_action = "recover".into();
    assert!(working(&Ok(busy.clone())));
    busy.arrays[0].running = false;
    assert!(!working(&Ok(busy)));
    assert!(!working(&Err(Trouble::NoService)));
    assert!(WORKING < REFRESH);
}

#[tokio::test]
async fn the_job_ends_when_the_panel_does() {
    let (commands, command_rx) = mpsc::channel::<Action>(1);
    let (tx, updates) = mpsc::channel(8);
    let task = tokio::spawn(watch(
        Fake::new(vec![Ok(world(true))]),
        command_rx,
        Outbox::new("raid", tx),
        Duration::from_secs(60),
    ));
    drop(updates);
    drop(commands);
    timeout(WAIT, task).await.expect("it ended").unwrap();
}
