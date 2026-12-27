//! Test doubles for the agent's integration tests: a fake polkit helper behind a Unix
//! socket, a screen that answers from a script, and a way to call the agent as polkit.

#![allow(dead_code)]

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use sysdeck_auth::{AGENT_PATH, Agent, Ask, SystemHelper};
use sysdeck_testutil::PrivateBus;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    runtime::Handle,
    sync::mpsc,
    task::JoinHandle,
};
use zbus::{Connection, Variant};

/// The user id the tests ask to authenticate as, and the name `passwd` gives it.
pub const UID: u32 = 4242;
pub const USER: &str = "alice";

/// The name polkit owns on the bus; the agent only serves the one that owns it.
pub const POLKIT_NAME: &str = "org.freedesktop.PolicyKit1";

/// The answer the fake helper accepts.
pub const RIGHT_ANSWER: &str = "hunter2";

pub fn tempdir() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-auth-it-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// What the fake helper saw of one conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub user: String,
    pub cookie: String,
    /// What was answered to the prompt; `None` if the agent hung up first.
    pub answer: Option<String>,
}

/// Stands in for polkit's helper on the socket the agent connects to: it reads the user
/// and the cookie, says `preamble`, asks for a secret and judges the answer.
pub struct FakeHelper {
    pub socket: PathBuf,
    pub seen: Arc<Mutex<Vec<Seen>>>,
}

impl FakeHelper {
    pub fn start(dir: &Path, preamble: Vec<&'static str>) -> Self {
        let socket = dir.join("helper.socket");
        let listener = UnixListener::bind(&socket).unwrap();
        let seen = Arc::new(Mutex::new(vec![]));
        let record = seen.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(converse(stream, preamble.clone(), record.clone()));
            }
        });
        Self { socket, seen }
    }
}

async fn converse(stream: UnixStream, preamble: Vec<&'static str>, seen: Arc<Mutex<Vec<Seen>>>) {
    let _ = try_converse(stream, preamble, seen).await;
}

async fn try_converse(
    stream: UnixStream,
    preamble: Vec<&'static str>,
    seen: Arc<Mutex<Vec<Seen>>>,
) -> Option<()> {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let user = lines.next_line().await.ok()??;
    let cookie = lines.next_line().await.ok()??;
    for line in preamble {
        write.write_all(format!("{line}\n").as_bytes()).await.ok()?;
    }
    write
        .write_all(b"PAM_PROMPT_ECHO_OFF Secret word: \n")
        .await
        .ok()?;
    let answer = lines.next_line().await.ok()?;
    let verdict = if answer.as_deref() == Some(RIGHT_ANSWER) {
        "SUCCESS"
    } else {
        "FAILURE"
    };
    seen.lock().unwrap().push(Seen {
        user,
        cookie,
        answer,
    });
    write
        .write_all(format!("{verdict}\n").as_bytes())
        .await
        .ok()
}

/// What the scripted screen does with a prompt.
pub enum Mode {
    /// Answers in turn; `None` gives up, and so does running out of answers.
    Answers(Vec<Option<&'static str>>),
    /// Keeps the prompt open and never answers.
    Hold,
}

pub type Log = Arc<Mutex<Vec<String>>>;

/// Plays the screen: answers prompts from `mode` and logs everything it is asked.
pub fn screen(mut asks: mpsc::Receiver<Ask>, mut mode: Mode) -> (Log, JoinHandle<()>) {
    let log = Log::default();
    let out = log.clone();
    let task = tokio::spawn(async move {
        let mut held = vec![];
        while let Some(ask) = asks.recv().await {
            let line = match ask {
                Ask::Begin(c) => format!("begin:{}:{}", c.user, c.action_id),
                Ask::Prompt { text, echo, reply } => {
                    match &mut mode {
                        Mode::Answers(answers) => {
                            let next = (!answers.is_empty()).then(|| answers.remove(0)).flatten();
                            let _ = reply.send(next.map(sysdeck_core::typed::Typed::of));
                        }
                        Mode::Hold => held.push(reply),
                    }
                    format!("prompt:{text}:{echo}")
                }
                Ask::Notice { text, error } => {
                    format!("{}:{text}", if error { "error" } else { "info" })
                }
                Ask::Failed { attempts_left } => format!("failed:{attempts_left}"),
                Ask::End => "end".to_owned(),
            };
            out.lock().unwrap().push(line);
        }
    });
    (log, task)
}

/// Waits until the screen has been told the request is over, then returns its log.
pub async fn finished(log: &Log) -> Vec<String> {
    for _ in 0..500 {
        let lines = log.lock().unwrap().clone();
        if lines.last().is_some_and(|last| last == "end") {
            return lines;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the request never ended: {:?}", log.lock().unwrap());
}

/// Waits until the log has a line that starts with `prefix`.
pub async fn wait_for(log: &Log, prefix: &str) {
    for _ in 0..500 {
        if log.lock().unwrap().iter().any(|l| l.starts_with(prefix)) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no {prefix:?} in {:?}", log.lock().unwrap());
}

/// An agent served on its own connection, a screen behind it, and a second connection
/// that plays polkit.
pub struct Rig {
    pub bus: PrivateBus,
    pub agent: Connection,
    pub polkit: Connection,
    pub log: Log,
    screen: Option<JoinHandle<()>>,
}

impl Rig {
    pub async fn start(helper: SystemHelper, mode: Mode) -> Self {
        let dir = tempdir();
        let passwd = dir.join("passwd");
        fs::write(
            &passwd,
            format!("{USER}:x:{UID}:{UID}::/home/{USER}:/bin/sh\n"),
        )
        .unwrap();
        let bus = PrivateBus::start();
        let (agent, asks) = Agent::new(helper, Handle::current());
        let agent = bus
            .builder()
            .serve_at(AGENT_PATH, agent.with_passwd(passwd))
            .build()
            .await
            .unwrap();
        let polkit = bus.connect().await;
        polkit.request_name(POLKIT_NAME).await.unwrap();
        let (log, task) = screen(asks, mode);
        Self {
            bus,
            agent,
            polkit,
            log,
            screen: Some(task),
        }
    }

    /// Ends the screen, which drops the channel the agent asks on, as a shell that has
    /// quit would.
    pub async fn close_screen(&mut self) {
        if let Some(task) = self.screen.take() {
            task.abort();
            let _ = task.await;
        }
    }

    /// A rig whose helper is a [`FakeHelper`] on a socket.
    pub async fn with_fake_helper(preamble: Vec<&'static str>, mode: Mode) -> (Self, FakeHelper) {
        let fake = FakeHelper::start(&tempdir(), preamble);
        let helper = SystemHelper::new(&fake.socket, vec![]);
        (Self::start(helper, mode).await, fake)
    }

    /// Polkit asking the agent to authenticate `uid`; the reply is what polkit hears.
    pub async fn begin(&self, cookie: &str, uid: u32) -> zbus::Result<()> {
        self.begin_from(&self.polkit, cookie, uid).await
    }

    /// The same call, sent from any connection of the bus.
    pub async fn begin_from(&self, from: &Connection, cookie: &str, uid: u32) -> zbus::Result<()> {
        let identities = vec![("unix-user", HashMap::from([("uid", Variant::from(uid))]))];
        from.call_method(
            Some(self.agent.unique_name().unwrap().to_string()),
            AGENT_PATH,
            Some("org.freedesktop.PolicyKit1.AuthenticationAgent"),
            "BeginAuthentication",
            &(
                "org.example.act",
                "Authentication is needed",
                "",
                HashMap::<&str, &str>::new(),
                cookie,
                identities,
            ),
        )
        .await
        .map(|_| ())
    }

    pub async fn cancel(&self, cookie: &str) {
        self.polkit
            .call_method(
                Some(self.agent.unique_name().unwrap().to_string()),
                AGENT_PATH,
                Some("org.freedesktop.PolicyKit1.AuthenticationAgent"),
                "CancelAuthentication",
                &(cookie,),
            )
            .await
            .unwrap();
    }
}

/// The D-Bus error name polkit would see.
pub fn error_name(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, _, _) => name.to_string(),
        other => panic!("not a method error: {other:?}"),
    }
}
