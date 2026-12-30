//! Who may: the first question, what the user says, sessions that belong to a connection.

use sysdeck_core::keyring::prompt::{Action, Verdict};
use zbus::OwnedObjectPath;

use super::*;

const DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
const NO_SESSION: &str = "org.freedesktop.Secret.Error.NoSession";

#[tokio::test(flavor = "multi_thread")]
async fn the_first_use_asks_with_the_program_and_what_it_wants() {
    let rig = rig("first", true, vec![Some(Verdict::Once); 2]).await;
    let session = rig.open_session(&rig.client).await;
    assert_eq!(
        rig.asked(),
        0,
        "opening a session gives nothing and asks nothing"
    );
    rig.store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    assert_eq!(
        *rig.user.asked.lock().unwrap(),
        [("/usr/bin/secret-tool".to_owned(), Action::Write)]
    );
    rig.store(&rig.client, &session, "B", &[("u", "b")], b"2", false)
        .await
        .unwrap();
    assert_eq!(
        rig.asked(),
        1,
        "this time holds for the connection and the action"
    );
    // Reading is another action: it is asked of its own.
    rig.search(&rig.client, &[]).await.unwrap();
    assert_eq!(
        rig.user.asked.lock().unwrap()[1],
        ("/usr/bin/secret-tool".to_owned(), Action::Read)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn another_connection_of_the_same_program_is_asked_for_this_time_only() {
    let rig = rig(
        "twice",
        true,
        vec![Some(Verdict::Once), Some(Verdict::Once)],
    )
    .await;
    rig.search(&rig.client, &[]).await.unwrap();
    let second = rig.bus.connect().await;
    rig.programs.set(&second, "/usr/bin/secret-tool", "aa");
    rig.search(&second, &[]).await.unwrap();
    assert_eq!(rig.asked(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn never_denies_every_call_and_nothing_more_is_asked() {
    // Never to reading, and never to writing: each is said once and then holds.
    let rig = rig("never", true, vec![Some(Verdict::Never); 2]).await;
    let session = rig.open_session(&rig.client).await;
    let denied = rig.search(&rig.client, &[]).await.unwrap_err();
    assert_eq!(error_name(&denied), DENIED);
    let stored = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await;
    assert_eq!(error_name(&stored.unwrap_err()), DENIED);
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let items = Vec::<OwnedObjectPath>::new();
    let secrets = service
        .call::<_, _, ()>("GetSecrets", &(items, session))
        .await;
    assert_eq!(error_name(&secrets.unwrap_err()), DENIED);
    assert_eq!(rig.asked(), 2);
    assert!(
        rig.shared
            .with(|state, _| state.shared_entries().unwrap().is_empty())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_who_closes_the_question_denies_this_call_and_is_asked_again() {
    let rig = rig("closed", true, vec![None, Some(Verdict::Once)]).await;
    let denied = rig.search(&rig.client, &[]).await.unwrap_err();
    assert_eq!(error_name(&denied), DENIED);
    assert!(rig.search(&rig.client, &[]).await.unwrap().is_empty());
    assert_eq!(rig.asked(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_cannot_be_told_is_denied_without_a_question() {
    let rig = rig("unknown", true, vec![Some(Verdict::Always)]).await;
    let stranger = rig.bus.connect().await;
    let denied = rig.search(&stranger, &[]).await.unwrap_err();
    assert_eq!(error_name(&denied), DENIED);
    assert_eq!(rig.asked(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_binary_is_a_new_program_and_asks_again() {
    let rig = rig(
        "replaced",
        true,
        vec![
            Some(Verdict::Always),
            Some(Verdict::Never),
            Some(Verdict::Always),
        ],
    )
    .await;
    rig.search(&rig.client, &[]).await.unwrap();
    let updated = rig.bus.connect().await;
    rig.programs.set(&updated, "/usr/bin/secret-tool", "bb");
    let denied = rig.search(&updated, &[]).await.unwrap_err();
    assert_eq!(error_name(&denied), DENIED);
    assert_eq!(rig.asked(), 2);
    // The answer for the file at that path now took the place of the old one, which is asked
    // again: never let in by what was said of another version.
    rig.search(&rig.client, &[]).await.unwrap();
    assert_eq!(rig.asked(), 3, "the old one is asked again");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_only_for_the_connection_that_opened_it() {
    let rig = rig("owner", true, vec![Some(Verdict::Always); 3]).await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    let thief = rig.bus.connect().await;
    rig.programs.set(&thief, "/usr/bin/thief", "cc");
    let stolen = rig.secret(&thief, &item, &session).await.unwrap_err();
    assert_eq!(error_name(&stolen), NO_SESSION);
    let close = rig.proxy(&thief, session.as_str(), SESSION).await;
    let closed = close.call::<_, _, ()>("Close", &()).await.unwrap_err();
    assert_eq!(error_name(&closed), NO_SESSION);
    assert!(rig.secret(&rig.client, &item, &session).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_session_is_no_session_and_its_object_is_gone() {
    let rig = rig("closed-session", true, vec![Some(Verdict::Always); 2]).await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    let proxy = rig.proxy(&rig.client, session.as_str(), SESSION).await;
    proxy.call::<_, _, ()>("Close", &()).await.unwrap();
    let after = rig.secret(&rig.client, &item, &session).await.unwrap_err();
    assert_eq!(error_name(&after), NO_SESSION);
    assert!(proxy.call::<_, _, ()>("Close", &()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_leaves_takes_its_sessions_with_it() {
    let rig = rig("leaves", true, vec![]).await;
    let leaver = rig.bus.connect().await;
    rig.programs.set(&leaver, "/usr/bin/secret-tool", "aa");
    let session = rig.open_session(&leaver).await;
    drop(leaver);
    let other = rig.bus.connect().await;
    let proxy = rig.proxy(&other, session.as_str(), SESSION).await;
    for _ in 0..100 {
        let error = proxy.call::<_, _, ()>("Close", &()).await.unwrap_err();
        if error_name(&error).ends_with("UnknownObject") {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the session of a connection that left is still there");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_holds_only_so_many_sessions() {
    let rig = rig("gate-many", true, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    for _ in 0..session::MOST_PER_CONNECTION {
        rig.open_session(&rig.client).await;
    }
    let one_more = service
        .call::<_, _, (OwnedValue, OwnedObjectPath)>("OpenSession", &("plain", Value::from("")))
        .await;
    assert_eq!(
        error_name(&one_more.unwrap_err()),
        "org.freedesktop.DBus.Error.Failed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_cannot_be_told_gets_no_session() {
    let rig = rig("gate-untold", true, vec![]).await;
    let stranger = rig.bus.connect().await;
    let service = rig.proxy(&stranger, SERVICE_PATH, SERVICE).await;
    let input = zbus::Variant::from("");
    let opened = service
        .call::<_, _, (OwnedValue, OwnedObjectPath)>("OpenSession", &("plain", input))
        .await;
    assert!(opened.is_err());
}
