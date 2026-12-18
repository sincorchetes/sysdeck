//! The job against the real service on a private bus: what the panel asks is what the keyring
//! does.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Duration};

use sysdeck_keyringd::{
    service::{NAME, PATH, Service, unsaved::Unsaved},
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

pub(super) const WAIT: Duration = Duration::from_secs(10);
const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

pub(super) struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    pub(super) folder: PathBuf,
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
    let owners = Arc::new(sysdeck_keyringd::owners::Everyone);
    let objects = server.object_server();
    let service = Service::new(shared.clone(), owners.clone());
    objects.at(PATH, service).await.unwrap();
    objects
        .at(PATH, Unsaved::new(shared, owners))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    (server, folder)
}

pub(super) async fn rig(label: &str) -> Rig {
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
    pub(super) async fn next(&mut self) -> Message {
        let update = timeout(WAIT, self.updates.recv())
            .await
            .expect("a message")
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    }

    pub(super) async fn state(&mut self) -> Snapshot {
        match self.next().await {
            Message::State(Ok(snapshot)) => snapshot,
            other => panic!("a reading was expected: {other:?}"),
        }
    }

    /// Asks, and answers with the result and the reading that follows it.
    pub(super) async fn ask(&mut self, command: Command) -> (Result<Done, Failure>, Snapshot) {
        self.commands.send(command).await.unwrap();
        // A reading that was due on its own, because the machine was slow, can come first.
        let done = loop {
            if let Message::Done(done) = self.next().await {
                break done;
            }
        };
        (done, self.state().await)
    }

    pub(super) async fn made(&mut self) {
        self.state().await;
        let (done, _) = self
            .ask(Command::Create {
                password: Secret::new("correct horse"),
                login: false,
            })
            .await;
        assert_eq!(done, Ok(Done::Created));
    }
}

pub(super) fn fields(name: &str, secret: Option<&str>) -> Fields {
    Fields {
        name: name.into(),
        attributes: BTreeMap::from([("user".to_owned(), "ana".to_owned())]),
        secret: secret.map(Secret::new),
        notes: secret.map(|_| Secret::new("a note")),
    }
}

pub(super) async fn added(rig: &mut Rig, kind: &str, name: &str, secret: &str) -> String {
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
    let (done, snapshot) = rig
        .ask(Command::Create {
            password: Secret::new("correct horse"),
            login: false,
        })
        .await;
    assert_eq!(done, Ok(Done::Created));
    assert_eq!((snapshot.vault, snapshot.items.len()), (Vault::Unlocked, 0));
    let (done, _) = rig
        .ask(Command::Create {
            password: Secret::new("again"),
            login: false,
        })
        .await;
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
