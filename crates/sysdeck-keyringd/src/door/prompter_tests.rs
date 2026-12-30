//! The prompter at the door, with the real handshake: started when the keyring needs to ask, it
//! comes in as the prompter and is asked; one that is not awaited, or is not the installed file,
//! is not.

use std::sync::Mutex;

use sysdeck_core::keyring::prompt::{Kind, PATH as PROMPTER_PATH};
use sysdeck_owners::door::{Role, let_in};
use zbus::{Connection, OwnedFd, connection::Builder, interface};

use super::*;
use crate::{pipe, prompt::Prompter};

/// The box, which answers what was typed and writes down what it was asked.
struct User(Arc<Mutex<Vec<String>>>);

#[interface(name = "org.sysdeck.KeyringPrompt1")]
impl User {
    fn ask(
        &self,
        kind: String,
        _details: std::collections::HashMap<String, String>,
    ) -> (bool, OwnedFd) {
        self.0.lock().unwrap().push(kind);
        (true, pipe::give("typed at the door").unwrap().into())
    }
}

/// Knocks at `door` as the prompter and serves `user` on what it was let in with.
async fn come_in(door: &Path, user: User) -> zbus::Result<Connection> {
    let stream = let_in(door, Role::Prompter, || {}).await?;
    Builder::unix_stream(stream)
        .p2p()
        .serve_at(PROMPTER_PATH, user)
        .build()
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_prompter_that_is_started_comes_in_at_the_door_and_is_asked() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let held: Arc<Mutex<Vec<Connection>>> = Arc::default();
    let (told, kept) = (asked.clone(), held.clone());
    let start: Start = Box::new(move |door| {
        let (told, kept) = (told.clone(), kept.clone());
        Box::pin(async move {
            let connection = come_in(&door, User(told)).await.unwrap();
            kept.lock().unwrap().push(connection);
        })
    });
    let Some(rig) = rig("prompter", start, Duration::from_secs(10), None).await else {
        return;
    };
    let typed = rig.prompter.ask(Kind::Unlock, None, false).await.unwrap();
    assert_eq!(
        typed.as_deref().map(String::as_str),
        Some("typed at the door")
    );
    assert_eq!(*asked.lock().unwrap(), ["unlock"]);
    assert_eq!(held.lock().unwrap().len(), 1, "started once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompter_that_was_not_awaited_is_sent_away() {
    let Some(rig) = rig(
        "unawaited",
        nobody_starts(),
        Duration::from_millis(100),
        None,
    )
    .await
    else {
        return;
    };
    let asked = Arc::new(Mutex::new(Vec::new()));
    // Let in by the handshake, then hung up on: nobody waited for it.
    if let Ok(connection) = come_in(&rig.socket, User(asked.clone())).await {
        let mut messages = zbus::MessageStream::from(&connection);
        let hung_up = tokio::time::timeout(Duration::from_secs(5), async {
            while messages.next().await.is_some() {}
        })
        .await;
        assert!(hung_up.is_ok(), "the keyring did not hang up");
    }
    assert!(rig.prompter.ask(Kind::Unlock, None, false).await.is_err());
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_the_prompter_is_not_let_in_as_one() {
    let refused: Arc<Mutex<Option<bool>>> = Arc::default();
    let said = refused.clone();
    let start: Start = Box::new(move |door| {
        let said = said.clone();
        Box::pin(async move {
            let came = come_in(&door, User(Arc::default())).await;
            *said.lock().unwrap() = Some(came.is_err());
        })
    });
    let prompter = Some("sysdeck-keyring-prompt");
    let Some(rig) = rig("stranger", start, Duration::from_secs(2), prompter).await else {
        return;
    };
    assert!(rig.prompter.ask(Kind::Unlock, None, false).await.is_err());
    assert_eq!(*refused.lock().unwrap(), Some(true));
}
