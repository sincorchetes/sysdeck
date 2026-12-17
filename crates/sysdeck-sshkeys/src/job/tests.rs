use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixListener,
    sync::mpsc,
    time::timeout,
};

use super::*;
use crate::{
    kex::Kex,
    store::{Kind, tests::Folder},
};

const LONG: Duration = Duration::from_secs(60);
const WAIT: Duration = Duration::from_secs(10);

struct Watching {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
}

impl Watching {
    fn start(folder: &Folder, socket: Option<PathBuf>) -> Self {
        Self::start_with(folder, socket, Kex::default())
    }

    fn start_with(folder: &Folder, socket: Option<PathBuf>, kex: Kex) -> Self {
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, updates) = mpsc::channel(32);
        let place = Place {
            folder: folder.0.clone(),
            socket,
            shown: "~/.ssh".into(),
            kex,
        };
        tokio::spawn(watch(place, command_rx, Outbox::new(ID, tx), LONG));
        Self { commands, updates }
    }

    async fn next(&mut self) -> Message {
        let update = timeout(WAIT, self.updates.recv())
            .await
            .expect("a message")
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    }

    async fn state(&mut self) -> Snapshot {
        match self.next().await {
            Message::State(Ok(snapshot)) => snapshot,
            other => panic!("a reading was expected: {other:?}"),
        }
    }

    /// Asks, and answers with the result and the reading that follows it.
    async fn ask(&mut self, command: Command) -> (Result<Done, Failure>, Snapshot) {
        self.commands.send(command).await.unwrap();
        let Message::Done(done) = self.next().await else {
            panic!("a result was expected");
        };
        (done, self.state().await)
    }
}

fn spec(name: &str) -> Spec {
    Spec {
        name: name.into(),
        kind: Kind::Ed25519,
        comment: "me".into(),
        passphrase: Passphrase::default(),
    }
}

#[tokio::test]
async fn the_first_thing_it_says_is_the_keys_of_the_folder() {
    let folder = Folder::new();
    store::generate(&folder.0, &spec("old")).unwrap();
    let mut job = Watching::start(&folder, None);
    let snapshot = job.state().await;
    assert_eq!(snapshot.keys.len(), 1);
    assert_eq!((snapshot.agent, snapshot.folder.as_str()), (None, "~/.ssh"));
}

#[tokio::test]
async fn a_key_is_made_and_the_keys_are_read_again() {
    let folder = Folder::new();
    let mut job = Watching::start(&folder, None);
    assert!(job.state().await.keys.is_empty());
    let (done, snapshot) = job.ask(Command::Generate(spec("new"))).await;
    assert_eq!(done, Ok(Done::Made("new".into())));
    assert_eq!(snapshot.keys.len(), 1);
}

#[tokio::test]
async fn what_cannot_be_done_says_why_and_changes_nothing() {
    let folder = Folder::new();
    let key = store::generate(&folder.0, &spec("k")).unwrap();
    let mut job = Watching::start(&folder, None);
    job.state().await;
    let wrong = Command::Delete {
        name: "k".into(),
        fingerprint: "SHA256:other".into(),
    };
    let (done, snapshot) = job.ask(wrong).await;
    assert_eq!(done, Err(Failure::Store(store::Error::Changed)));
    assert_eq!(snapshot.keys, std::slice::from_ref(&key));
    let right = Command::Delete {
        name: "k".into(),
        fingerprint: key.fingerprint,
    };
    let (done, snapshot) = job.ask(right).await;
    assert_eq!(done, Ok(Done::Deleted("k".into())));
    assert!(snapshot.keys.is_empty());
}

#[tokio::test]
async fn a_comment_and_a_passphrase_are_changed() {
    let folder = Folder::new();
    let key = store::generate(&folder.0, &spec("k")).unwrap();
    let mut job = Watching::start(&folder, None);
    job.state().await;
    let comment = Command::SetComment {
        name: "k".into(),
        fingerprint: key.fingerprint.clone(),
        comment: "work".into(),
    };
    let (done, snapshot) = job.ask(comment).await;
    assert_eq!(done, Ok(Done::Commented("k".into())));
    assert_eq!(snapshot.keys[0].comment, "work");
    let lock = Command::ChangePassphrase {
        name: "k".into(),
        fingerprint: key.fingerprint,
        old: Passphrase::default(),
        new: Passphrase::new("secret"),
    };
    let (done, snapshot) = job.ask(lock).await;
    assert_eq!(done, Ok(Done::Passphrase("k".into())));
    assert_eq!(snapshot.keys[0].private, crate::model::Private::Locked);
}

#[tokio::test]
async fn asking_to_read_again_reads_again() {
    let folder = Folder::new();
    let mut job = Watching::start(&folder, None);
    job.state().await;
    store::generate(&folder.0, &spec("later")).unwrap();
    let (done, snapshot) = job.ask(Command::Refresh).await;
    assert_eq!(done, Ok(Done::Refreshed));
    assert_eq!(snapshot.keys.len(), 1);
}

/// An agent on a socket that answers every connection with `answer` (framed) and keeps what
/// it was asked.
fn agent_on(path: &Path, answers: Vec<Vec<u8>>) -> tokio::sync::mpsc::UnboundedReceiver<Vec<u8>> {
    let listener = UnixListener::bind(path).unwrap();
    let (asked, requests) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut answers = answers.into_iter().cycle();
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut head = [0_u8; 4];
            if stream.read_exact(&mut head).await.is_err() {
                continue;
            }
            let mut request = vec![0_u8; u32::from_be_bytes(head) as usize];
            if stream.read_exact(&mut request).await.is_err() {
                continue;
            }
            let _ = asked.send(request);
            let _ = stream.write_all(&answers.next().unwrap()).await;
        }
    });
    requests
}

fn framed(body: &[u8]) -> Vec<u8> {
    let mut out = u32::try_from(body.len()).unwrap().to_be_bytes().to_vec();
    out.extend_from_slice(body);
    out
}

#[tokio::test]
async fn a_key_is_given_to_the_agent_and_taken_out_of_it() {
    let folder = Folder::new();
    let key = store::generate(&folder.0, &spec("k")).unwrap();
    let socket = folder.0.join("agent.sock");
    // Every reading asks who is held; the agent says none, then yes to what it is asked.
    let none = framed(&[12, 0, 0, 0, 0]);
    let mut asked = agent_on(&socket, vec![none, framed(&[6])]);
    let mut job = Watching::start(&folder, Some(socket.clone()));
    let first = job.state().await;
    assert_eq!(first.agent, Some(vec![]));
    assert_eq!(asked.recv().await.unwrap(), [11]);

    let add = Command::AddToAgent {
        name: "k".into(),
        fingerprint: key.fingerprint.clone(),
        passphrase: Passphrase::default(),
    };
    job.commands.send(add).await.unwrap();
    assert_eq!(asked.recv().await.unwrap()[0], 17);
    let Message::Done(done) = job.next().await else {
        panic!("a result was expected");
    };
    assert_eq!(done, Ok(Done::Loaded("k".into())));
    job.state().await;

    let remove = Command::RemoveFromAgent {
        name: "k".into(),
        fingerprint: key.fingerprint,
    };
    job.commands.send(remove).await.unwrap();
    let request = loop {
        let request = asked.recv().await.unwrap();
        if request[0] == 18 {
            break request;
        }
    };
    assert_eq!(request[0], 18);
}

#[tokio::test]
async fn without_an_agent_it_says_so_when_asked_to_use_one() {
    let folder = Folder::new();
    let key = store::generate(&folder.0, &spec("k")).unwrap();
    let mut job = Watching::start(&folder, None);
    job.state().await;
    let add = Command::AddToAgent {
        name: "k".into(),
        fingerprint: key.fingerprint,
        passphrase: Passphrase::default(),
    };
    let (done, _) = job.ask(add).await;
    assert_eq!(done, Err(Failure::Agent(agent::Error::NoAgent)));
}

#[tokio::test]
async fn a_locked_key_needs_its_passphrase_to_go_to_the_agent() {
    let folder = Folder::new();
    let mut locked = spec("k");
    locked.passphrase = Passphrase::new("right");
    let key = store::generate(&folder.0, &locked).unwrap();
    let mut job = Watching::start(&folder, None);
    job.state().await;
    let add = |passphrase: &str| Command::AddToAgent {
        name: "k".into(),
        fingerprint: key.fingerprint.clone(),
        passphrase: Passphrase::new(passphrase),
    };
    let (done, _) = job.ask(add("wrong")).await;
    assert_eq!(done, Err(Failure::Store(store::Error::Passphrase)));
    let (done, _) = job.ask(add("right")).await;
    assert_eq!(done, Err(Failure::Agent(agent::Error::NoAgent)));
}

#[test]
fn the_place_is_the_folder_of_the_user_and_the_socket_of_the_agent() {
    use std::ffi::OsString;
    let some = |text: &str| Some(OsString::from(text));
    let place = Place::from(some("/home/ana"), some("/run/agent.sock")).unwrap();
    assert_eq!(place.folder, Path::new("/home/ana/.ssh"));
    assert_eq!(place.socket.as_deref(), Some(Path::new("/run/agent.sock")));
    assert_eq!(place.shown, "~/.ssh");
    let no_agent = Place::from(some("/home/ana"), some("")).unwrap();
    assert_eq!(no_agent.socket, None);
    assert_eq!(Place::from(some("/home/ana"), None).unwrap().socket, None);
    assert_eq!(Place::from(None, some("/x")), None);
    assert_eq!(Place::from(some(""), some("/x")), None);
}

#[tokio::test]
async fn without_a_home_it_says_so() {
    let (tx, mut rx) = mpsc::channel(4);
    let (_commands, command_rx) = mpsc::channel(1);
    job(command_rx, None).into_future(tx).await;
    let update = rx.recv().await.unwrap();
    assert!(matches!(
        *update.message.downcast::<Message>().unwrap(),
        Message::State(Err(_))
    ));
}

#[tokio::test]
async fn what_the_openssh_of_the_machine_does_is_in_every_reading() {
    let folder = Folder::new();
    let kex = Kex::On(vec!["mlkem768x25519-sha256".into()]);
    let mut job = Watching::start_with(&folder, None, kex.clone());
    assert_eq!(job.state().await.kex, kex);
    let (_, after) = job.ask(Command::Generate(spec("new"))).await;
    assert_eq!(after.kex, kex, "also after a change");
}
