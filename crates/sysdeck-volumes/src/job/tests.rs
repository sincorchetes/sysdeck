use std::sync::Mutex;

use futures_util::future::BoxFuture;
use sysdeck_panel::Update;
use tokio::time::timeout;

use super::*;

/// A storage that gives scripted readings and keeps what it was asked.
pub(crate) struct Fake<S, A> {
    pub reads: Mutex<Vec<Result<S, Trouble>>>,
    pub asked: Mutex<Vec<A>>,
    pub answer: Mutex<Result<(), Trouble>>,
    pub announce: bool,
    pub busy: bool,
}

impl<S: Clone, A> Fake<S, A> {
    pub(crate) fn new(reads: Vec<Result<S, Trouble>>) -> Arc<Self> {
        Arc::new(Self {
            reads: Mutex::new(reads),
            asked: Mutex::default(),
            answer: Mutex::new(Ok(())),
            announce: false,
            busy: false,
        })
    }
}

impl<S, A> Storage for Fake<S, A>
where
    S: Clone + Send + Sync + 'static,
    A: Send + 'static,
{
    type Snapshot = S;
    type Action = A;

    fn read(&self) -> BoxFuture<'_, Result<S, Trouble>> {
        let mut reads = self.reads.lock().unwrap();
        let next = if reads.len() > 1 {
            reads.remove(0)
        } else {
            reads[0].clone()
        };
        Box::pin(async move { next })
    }

    fn act(&self, action: A) -> BoxFuture<'_, Result<(), Trouble>> {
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

    fn working(&self, _: &S) -> bool {
        self.busy
    }
}

type Text = Fake<String, u32>;

const WAIT: Duration = Duration::from_secs(5);

struct Watching {
    commands: mpsc::Sender<u32>,
    updates: mpsc::Receiver<Update>,
}

impl Watching {
    fn start(storage: Arc<Text>, refresh: Duration) -> Self {
        let (commands, command_rx) = mpsc::channel(4);
        let (tx, updates) = mpsc::channel(32);
        let storage: Arc<Source<String, u32>> = storage;
        tokio::spawn(watch(storage, command_rx, Outbox::new("t", tx), refresh));
        Self { commands, updates }
    }

    async fn next(&mut self) -> Message<String> {
        let update = timeout(WAIT, self.updates.recv())
            .await
            .expect("a message")
            .unwrap();
        *update.message.downcast::<Message<String>>().unwrap()
    }
}

fn reading(text: &str) -> Result<String, Trouble> {
    Ok(text.to_owned())
}

#[tokio::test]
async fn the_first_thing_it_says_is_what_it_read() {
    let mut job = Watching::start(Text::new(vec![reading("one")]), Duration::from_secs(60));
    assert!(matches!(job.next().await, Message::State(Ok(s)) if s == "one"));
}

#[tokio::test]
async fn what_cannot_be_read_is_said_as_it_is() {
    let mut job = Watching::start(
        Text::new(vec![Err(Trouble::NoService)]),
        Duration::from_secs(60),
    );
    assert!(matches!(
        job.next().await,
        Message::State(Err(Trouble::NoService))
    ));
}

#[tokio::test]
async fn a_command_is_carried_out_and_the_result_and_a_new_reading_follow() {
    let storage = Text::new(vec![reading("before"), reading("after")]);
    let mut job = Watching::start(Arc::clone(&storage), Duration::from_secs(60));
    assert!(matches!(job.next().await, Message::State(Ok(_))));
    job.commands.send(7).await.unwrap();
    assert!(matches!(job.next().await, Message::Done(Ok(()))));
    assert!(matches!(job.next().await, Message::State(Ok(s)) if s == "after"));
    assert_eq!(*storage.asked.lock().unwrap(), [7]);
}

#[tokio::test]
async fn a_command_that_fails_says_why() {
    let storage = Text::new(vec![reading("x")]);
    *storage.answer.lock().unwrap() = Err(Trouble::other("not allowed"));
    let mut job = Watching::start(storage, Duration::from_secs(60));
    job.next().await;
    job.commands.send(1).await.unwrap();
    assert!(
        matches!(job.next().await, Message::Done(Err(Trouble::Other(t))) if t == "not allowed")
    );
}

#[tokio::test]
async fn a_change_that_is_announced_is_read_again_by_itself() {
    let storage = Arc::new(Text {
        announce: true,
        reads: Mutex::new(vec![reading("old"), reading("new")]),
        asked: Mutex::default(),
        answer: Mutex::new(Ok(())),
        busy: false,
    });
    let mut job = Watching::start(storage, Duration::from_secs(60));
    assert!(matches!(job.next().await, Message::State(Ok(s)) if s == "old"));
    assert!(matches!(job.next().await, Message::State(Ok(s)) if s == "new"));
}

#[tokio::test]
async fn it_reads_again_after_the_refresh_time() {
    let mut job = Watching::start(Text::new(vec![reading("x")]), Duration::from_millis(50));
    job.next().await;
    assert!(matches!(job.next().await, Message::State(Ok(_))));
}

#[tokio::test(start_paused = true)]
async fn something_that_is_working_is_read_sooner_than_the_refresh_time() {
    let storage = Arc::new(Text {
        busy: true,
        reads: Mutex::new(vec![reading("x")]),
        asked: Mutex::default(),
        answer: Mutex::new(Ok(())),
        announce: false,
    });
    let started = tokio::time::Instant::now();
    let mut job = Watching::start(storage, Duration::from_millis(60_000));
    job.next().await;
    assert!(matches!(job.next().await, Message::State(Ok(_))));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "it waited the shorter time"
    );
    assert!(WORKING < REFRESH);
}

#[tokio::test]
async fn the_job_ends_when_the_panel_does() {
    let (commands, command_rx) = mpsc::channel::<u32>(1);
    let (tx, updates) = mpsc::channel(8);
    let storage: Arc<Source<String, u32>> = Text::new(vec![reading("x")]);
    let task = tokio::spawn(watch(
        storage,
        command_rx,
        Outbox::new("t", tx),
        Duration::from_secs(60),
    ));
    drop(updates);
    drop(commands);
    timeout(WAIT, task).await.expect("it ended").unwrap();
}
