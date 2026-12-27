//! What the agent does when the keyring is not there or is locked: it asks the user only when
//! it may, and never keeps or gives what it should not.

use std::{path::PathBuf, sync::Arc};

use sysdeck_testutil::PrivateBus;
use zbus::Proxy;

use super::tests::{PASSWORD, Rig, error_of, get, names, path, psk_of, rig, save, wifi};
use super::*;
use crate::prompt::tests::Script;

const UUID: &str = "0f7c4d2e-1111-4222-8333-444455556666";
const OTHER: &str = "aaaaaaaa-1111-4222-8333-444455556666";
const WIFI: &str = "802-11-wireless-security";
const NAME: &str = "org.sysdeck.test.agent";

#[tokio::test(flavor = "multi_thread")]
async fn with_no_keyring_nothing_is_kept_and_nobody_is_asked() {
    let rig = rig("nokeyring", false, false, Script::typing(&[PASSWORD])).await;
    save(&rig, wifi(UUID, Some("x"))).await;
    let error = get(&rig, wifi(UUID, None), WIFI, 0x1).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
    rig.client
        .call::<_, _, ()>("DeleteSecrets", &(wifi(UUID, None), path()))
        .await
        .unwrap();
    assert!(rig.script.asked().is_empty());
    assert!(!rig.shared.with(|state, _| state.exists()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_keyring_is_not_opened_for_a_request_that_may_not_ask_the_user() {
    let rig = rig("quiet", true, false, Script::typing(&[PASSWORD])).await;
    let error = get(&rig, wifi(UUID, None), WIFI, 0).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
    assert!(rig.script.asked().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_keyring_is_opened_by_asking_the_user_when_the_request_may() {
    let rig = rig("ask", true, true, Script::typing(&[PASSWORD])).await;
    save(&rig, wifi(UUID, Some("kept"))).await;
    rig.shared.lock();
    let answer = get(&rig, wifi(UUID, None), WIFI, 0x1).await.unwrap();
    assert_eq!(psk_of(&answer), "kept");
    assert_eq!(rig.script.asked().len(), 1);
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_closing_the_question_is_the_user_cancelling_it() {
    let rig = rig("cancel", true, false, Script::new(vec![Ok(None)])).await;
    let error = get(&rig, wifi(UUID, None), WIFI, 0x1).await.unwrap_err();
    assert!(error_of(&error).ends_with("UserCanceled"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_window_to_ask_in_it_is_no_secrets() {
    let rig = rig("nowindow", true, false, Script::new(vec![Err(())])).await;
    let error = get(&rig, wifi(UUID, None), WIFI, 0x1).await.unwrap_err();
    assert!(error_of(&error).ends_with("NoSecrets"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn keeping_what_was_just_typed_opens_a_locked_keyring_by_asking_and_gives_up_quietly() {
    let rig = rig("savelocked", true, false, Script::typing(&[PASSWORD])).await;
    save(&rig, wifi(UUID, Some("x"))).await;
    assert_eq!(rig.script.asked().len(), 1);
    assert_eq!(names(&rig).len(), 1);
    rig.shared.lock();
    let closed = Script::new(vec![Ok(None)]);
    let rig2 = rig_again(&rig, closed).await;
    save(&rig2, wifi(OTHER, Some("y"))).await;
    rig.shared
        .with(|state, now| state.unlock(PASSWORD.as_bytes(), now))
        .unwrap();
    assert_eq!(names(&rig).len(), 1, "what could not be asked is not kept");
}

/// The same vault, with an agent that asks another script.
async fn rig_again(rig: &Rig, script: Script) -> Rig {
    let bus = PrivateBus::start();
    let script = Arc::new(script);
    let server = bus.connect().await;
    let agent = Agent::new(rig.shared.clone(), script.clone(), bus.connect().await);
    serve(&server, agent).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let client = Proxy::new(
        &super::tests::networkmanager_on(&bus).await,
        NAME,
        PATH,
        "org.freedesktop.NetworkManager.SecretAgent",
    )
    .await
    .unwrap();
    Rig {
        _bus: bus,
        _server: server,
        folder: PathBuf::from("/nonexistent-so-nothing-is-removed"),
        shared: rig.shared.clone(),
        script,
        client,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_without_secrets_keeps_nothing() {
    let rig = rig("empty", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, None)).await;
    assert!(names(&rig).is_empty());
}
