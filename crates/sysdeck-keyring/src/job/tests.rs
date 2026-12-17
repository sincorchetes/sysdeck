//! The job against the real service on a private bus: what the panel asks is what the keyring
//! does.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Duration};

use sysdeck_keyringd::{
    service::{NAME, PATH, Service},
    shared::Shared,
    state::State,
};
use sysdeck_panel::Update;
use sysdeck_testutil::PrivateBus;
use sysdeck_vault::crypto::Params;
use tokio::{sync::mpsc, time::timeout};
use zbus::Connection;

use super::*;
use crate::model::Vault;

const WAIT: Duration = Duration::from_secs(10);
const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    folder: PathBuf,
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn serve(bus: &PrivateBus, label: &str) -> (Connection, PathBuf) {
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyring-job-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Service::new(shared))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    (server, folder)
}

async fn rig(label: &str) -> Rig {
    let bus = PrivateBus::start();
    let (server, folder) = serve(&bus, label).await;
    let client = bus.connect().await;
    let (commands, command_rx) = mpsc::channel(8);
    let (tx, updates) = mpsc::channel(32);
    tokio::spawn(watch(client.clone(), command_rx, Outbox::new(ID, tx)));
    Rig {
        _bus: bus,
        _server: server,
        folder,
        commands,
        updates,
    }
}

impl Rig {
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

    async fn made(&mut self) {
        self.state().await;
        let (done, _) = self
            .ask(Command::Create(Secret::new("correct horse")))
            .await;
        assert_eq!(done, Ok(Done::Created));
    }
}

fn fields(name: &str, secret: Option<&str>) -> Fields {
    Fields {
        name: name.into(),
        attributes: BTreeMap::from([("user".to_owned(), "ana".to_owned())]),
        secret: secret.map(Secret::new),
        notes: secret.map(|_| Secret::new("a note")),
    }
}

async fn added(rig: &mut Rig, kind: &str, name: &str, secret: &str) -> String {
    let command = Command::Add {
        kind: kind.into(),
        fields: fields(name, Some(secret)),
    };
    let (done, snapshot) = rig.ask(command).await;
    assert_eq!(done, Ok(Done::Added(name.into())));
    snapshot
        .items
        .iter()
        .find(|item| item.name == name)
        .unwrap()
        .id
        .clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_thing_it_says_is_that_there_is_no_vault_and_then_it_is_made() {
    let mut rig = rig("first").await;
    assert_eq!(rig.state().await.vault, Vault::Missing);
    let (done, snapshot) = rig.ask(Command::Create(Secret::new("correct horse"))).await;
    assert_eq!(done, Ok(Done::Created));
    assert_eq!((snapshot.vault, snapshot.items.len()), (Vault::Unlocked, 0));
    let (done, _) = rig.ask(Command::Create(Secret::new("again"))).await;
    assert_eq!(done, Err(Failure::Exists));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_entry_is_added_listed_copied_changed_and_deleted() {
    let mut rig = rig("crud").await;
    rig.made().await;
    let id = added(&mut rig, "password", "bank", "s3cret").await;
    let copy = Command::Copy {
        id: id.clone(),
        name: "bank".into(),
        code: false,
    };
    let (done, _) = rig.ask(copy.clone()).await;
    assert_eq!(
        done,
        Ok(Done::Copied {
            name: "bank".into(),
            text: Secret::new("s3cret")
        })
    );
    // Changed with no new secret: it keeps the one it has, and the notes.
    let keep = Command::Change {
        id: id.clone(),
        fields: fields("bank 2", None),
    };
    let (done, snapshot) = rig.ask(keep).await;
    assert_eq!(done, Ok(Done::Changed("bank 2".into())));
    assert_eq!(snapshot.items[0].name, "bank 2");
    let (done, _) = rig.ask(copy).await;
    assert!(matches!(done, Ok(Done::Copied { text, .. }) if text.as_str() == "s3cret"));
    let (done, snapshot) = rig
        .ask(Command::Delete {
            id: id.clone(),
            name: "bank 2".into(),
        })
        .await;
    assert_eq!(done, Ok(Done::Deleted("bank 2".into())));
    assert!(snapshot.items.is_empty());
    let (done, _) = rig
        .ask(Command::Delete {
            id,
            name: "x".into(),
        })
        .await;
    assert_eq!(done, Err(Failure::Missing));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_secret_replaces_the_old_one() {
    let mut rig = rig("replace").await;
    rig.made().await;
    let id = added(&mut rig, "password", "bank", "old").await;
    let change = Command::Change {
        id: id.clone(),
        fields: fields("bank", Some("new")),
    };
    let _ = rig.ask(change).await;
    let copy = Command::Copy {
        id,
        name: "bank".into(),
        code: false,
    };
    let (done, _) = rig.ask(copy).await;
    assert!(matches!(done, Ok(Done::Copied { text, .. }) if text.as_str() == "new"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_one_time_entry_has_its_code_in_the_reading_and_copies_its_code() {
    let mut rig = rig("totp").await;
    rig.made().await;
    let id = added(&mut rig, "totp", "mail", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").await;
    let copy = Command::Copy {
        id: id.clone(),
        name: "mail".into(),
        code: true,
    };
    let (done, snapshot) = rig.ask(copy).await;
    let (code, left) = snapshot.codes[&id].clone();
    assert_eq!(code.len(), 6);
    assert!((1..=30).contains(&left));
    let Ok(Done::Copied { text, .. }) = done else {
        panic!("copied")
    };
    assert_eq!(text.as_str().len(), 6);
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_unlocking_and_the_wrong_password_say_what_happened() {
    let mut rig = rig("lock").await;
    rig.made().await;
    let id = added(&mut rig, "password", "bank", "s3cret").await;
    let (done, snapshot) = rig.ask(Command::Lock).await;
    assert_eq!(done, Ok(Done::Locked));
    assert_eq!((snapshot.vault, snapshot.items.len()), (Vault::Locked, 0));
    let copy = Command::Copy {
        id,
        name: "bank".into(),
        code: false,
    };
    let (done, _) = rig.ask(copy).await;
    assert_eq!(done, Err(Failure::Locked));
    let (done, _) = rig.ask(Command::Unlock(Secret::new("wrong"))).await;
    assert_eq!(done, Err(Failure::Password));
    let (done, snapshot) = rig.ask(Command::Unlock(Secret::new("correct horse"))).await;
    assert_eq!(done, Ok(Done::Unlocked));
    assert_eq!((snapshot.vault, snapshot.items.len()), (Vault::Unlocked, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_entry_outside_the_limits_is_invalid_and_a_new_password_opens() {
    let mut rig = rig("invalid").await;
    rig.made().await;
    let command = Command::Add {
        kind: "password".into(),
        fields: fields("", Some("x")),
    };
    let (done, _) = rig.ask(command).await;
    assert_eq!(done, Err(Failure::Invalid));
    let command = Command::Add {
        kind: "nonsense".into(),
        fields: fields("x", Some("x")),
    };
    let (done, _) = rig.ask(command).await;
    assert_eq!(done, Err(Failure::Invalid));
    let (done, _) = rig
        .ask(Command::SetPassword(Secret::new("another one")))
        .await;
    assert_eq!(done, Ok(Done::PasswordSet));
    let _ = rig.ask(Command::Lock).await;
    let (done, _) = rig.ask(Command::Unlock(Secret::new("correct horse"))).await;
    assert_eq!(done, Err(Failure::Password));
    let (done, _) = rig.ask(Command::Unlock(Secret::new("another one"))).await;
    assert_eq!(done, Ok(Done::Unlocked));
}

#[tokio::test(flavor = "multi_thread")]
async fn touching_and_asking_again_are_fine_even_when_locked() {
    let mut rig = rig("touch").await;
    rig.state().await;
    let (done, _) = rig.ask(Command::Touch).await;
    assert_eq!(done, Ok(Done::Refreshed));
    let (done, _) = rig.ask(Command::Refresh).await;
    assert_eq!(done, Ok(Done::Refreshed));
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_service_it_says_so() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    assert_eq!(client::read(&client).await.unwrap_err(), Failure::NoService);
    assert_eq!(
        client::run(&client, Command::Lock).await.unwrap_err(),
        Failure::NoService
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reading_that_cannot_be_made_is_told_to_the_panel() {
    let (tx, mut updates) = mpsc::channel(4);
    let (_commands, command_rx) = mpsc::channel(1);
    let bus = PrivateBus::start();
    tokio::spawn(watch(bus.connect().await, command_rx, Outbox::new(ID, tx)));
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    let message = *update.message.downcast::<Message>().unwrap();
    assert!(matches!(message, Message::State(Err(Failure::NoService))));
}

#[tokio::test(flavor = "multi_thread")]
async fn unlocking_what_is_not_there_says_there_is_no_vault() {
    let mut rig = rig("novault").await;
    rig.state().await;
    let (done, _) = rig.ask(Command::Unlock(Secret::new("x"))).await;
    assert_eq!(done, Err(Failure::NoVault));
}

fn method_error(name: &str) -> zbus::Error {
    let message = zbus::message::Message::method_call("/a", "B")
        .build(&())
        .unwrap();
    zbus::Error::MethodError(name.to_owned().try_into().unwrap(), None, message)
}

#[test]
fn what_the_service_names_is_what_the_panel_says() {
    let of = |name: &str| Failure::of(&method_error(name));
    assert_eq!(of("org.sysdeck.Keyring1.Error.Locked"), Failure::Locked);
    assert_eq!(of("org.sysdeck.Keyring1.Error.NoVault"), Failure::NoVault);
    assert_eq!(of("org.sysdeck.Keyring1.Error.Exists"), Failure::Exists);
    assert_eq!(of("org.sysdeck.Keyring1.Error.Password"), Failure::Password);
    assert_eq!(of("org.sysdeck.Keyring1.Error.Missing"), Failure::Missing);
    assert_eq!(of("org.sysdeck.Keyring1.Error.Invalid"), Failure::Invalid);
    for name in ["ServiceUnknown", "NameHasNoOwner", "NoReply"] {
        assert_eq!(
            of(&format!("org.freedesktop.DBus.Error.{name}")),
            Failure::NoService
        );
    }
    assert!(matches!(of("org.example.Error.Odd"), Failure::Other(_)));
}
