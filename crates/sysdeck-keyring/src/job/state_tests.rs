//! The job against the real service: what happens when it is locked, wrong, or not there.

use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};

use super::tests::{WAIT, added, fields, rig};
use super::*;
use crate::model::Vault;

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
