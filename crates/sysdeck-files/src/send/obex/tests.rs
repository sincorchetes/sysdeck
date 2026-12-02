//! The OBEX client against an OBEX service that lives on a private bus: it takes a file,
//! says how far it is, and can be made to refuse, to stay silent or to be asked to stop.

use std::{collections::HashMap, path::PathBuf, time::Duration};

use zbus::OwnedVariant;

use super::fake::{Fake, PHONE, SESSION, Scenario, fake};
use super::*;

fn peer() -> Peer {
    Peer {
        address: PHONE.into(),
        name: "phone".into(),
    }
}

fn files(scratch: &crate::scratch::Scratch, count: usize) -> Vec<PathBuf> {
    (0..count)
        .map(|n| scratch.file(&format!("f{n}.txt"), &"x".repeat(100)))
        .collect()
}

fn quick() -> Patience {
    Patience {
        to_accept: Duration::from_millis(400),
        stalled: Duration::from_millis(400),
    }
}

async fn run(
    fake: &Fake,
    files: &[PathBuf],
    cancel: &Cancel,
    patience: &Patience,
) -> (Result<usize, Trouble>, Vec<Step>) {
    let (tx, mut rx) = mpsc::channel(256);
    let result = send(&fake.client, &peer(), files, &tx, cancel, patience).await;
    drop(tx);
    let mut steps = Vec::new();
    while let Some(step) = rx.recv().await {
        steps.push(step);
    }
    (result, steps)
}

#[tokio::test]
async fn files_are_sent_one_after_another_and_the_progress_is_told() {
    let scratch = crate::scratch::Scratch::new();
    let files = files(&scratch, 2);
    let fake = fake(Scenario::Accepts).await;
    let (result, steps) = run(&fake, &files, &Cancel::default(), &Patience::default()).await;
    assert_eq!(result, Ok(2));
    assert_eq!(steps.first().map(|s| (s.number, s.total)), Some((1, 2)));
    let last = steps.last().unwrap();
    assert_eq!((last.number, last.sent, last.size), (2, 100, 100));
    assert!(
        steps.iter().any(|s| s.sent == 50 && s.number == 1),
        "{steps:?}"
    );
    assert_eq!(steps[0].file, "f0.txt");
    let calls = fake.calls.lock().unwrap().clone();
    assert_eq!(calls[0], format!("CreateSession {PHONE} Some(\"opp\")"));
    assert!(calls[1].starts_with("SendFile ") && calls[1].ends_with("f0.txt"));
    assert!(calls[2].ends_with("f1.txt"));
    assert_eq!(calls[3], format!("RemoveSession {SESSION}"));
}

#[tokio::test]
async fn a_device_that_refuses_ends_the_sending_and_the_session_is_still_closed() {
    let scratch = crate::scratch::Scratch::new();
    let files = files(&scratch, 3);
    let fake = fake(Scenario::Refuses).await;
    let (result, _) = run(&fake, &files, &Cancel::default(), &Patience::default()).await;
    assert_eq!(result, Err(Trouble::Refused));
    let calls = fake.calls.lock().unwrap().clone();
    assert_eq!(
        calls.iter().filter(|c| c.starts_with("SendFile")).count(),
        1
    );
    assert_eq!(calls.last().unwrap(), &format!("RemoveSession {SESSION}"));
}

#[tokio::test]
async fn a_device_whose_user_never_answers_is_given_up_and_the_transfer_is_cancelled() {
    let scratch = crate::scratch::Scratch::new();
    let files = files(&scratch, 1);
    let fake = fake(Scenario::Silent).await;
    let (result, _) = run(&fake, &files, &Cancel::default(), &quick()).await;
    assert_eq!(result, Err(Trouble::NoAnswer));
    assert!(fake.calls.lock().unwrap().contains(&"Cancel".to_owned()));
}

#[tokio::test]
async fn a_request_to_stop_cancels_the_transfer() {
    let scratch = crate::scratch::Scratch::new();
    let files = files(&scratch, 1);
    let fake = fake(Scenario::Silent).await;
    let cancel = Cancel::default();
    let asker = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        asker.cancel();
    });
    let (result, _) = run(&fake, &files, &cancel, &Patience::default()).await;
    assert_eq!(result, Err(Trouble::Cancelled));
    assert!(fake.calls.lock().unwrap().contains(&"Cancel".to_owned()));
}

#[test]
fn only_paths_of_the_service_are_ever_called() {
    assert!(object("/org/bluez/obex/client/session0").is_ok());
    for bad in [
        "/org/bluez/obex",
        "/org/bluez",
        "/",
        "/org/freedesktop/systemd1",
        "",
    ] {
        assert!(object(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn what_changed_in_a_transfer_is_taken_and_a_change_that_is_nothing_is_not_news() {
    let mut now = Now::default();
    let props = |status: &str, sent: u64| -> Properties {
        HashMap::from([
            (
                "Status".to_owned(),
                OwnedVariant::try_from(zbus::Variant::from(status)).unwrap(),
            ),
            (
                "Transferred".to_owned(),
                OwnedVariant::try_from(zbus::Variant::from(sent)).unwrap(),
            ),
        ])
    };
    assert!(now.apply(&props("active", 10)));
    assert!(!now.apply(&props("active", 10)));
    assert!(now.apply(&props("complete", 100)));
    assert_eq!((now.status.as_str(), now.sent), ("complete", 100));
    assert!(!now.apply(&HashMap::new()));
}

#[tokio::test]
async fn a_transfer_that_starts_and_then_stops_is_told_apart_from_one_nobody_accepted() {
    let scratch = crate::scratch::Scratch::new();
    let files = files(&scratch, 1);
    let fake = fake(Scenario::Stalls).await;
    let (result, steps) = run(&fake, &files, &Cancel::default(), &quick()).await;
    assert_eq!(result, Err(Trouble::Stalled));
    assert!(steps.iter().any(|s| s.sent == 10));
    assert!(fake.calls.lock().unwrap().contains(&"Cancel".to_owned()));
}

/// Nothing installed on the machine may start on the private bus: a test that asks for a
/// service that is not there must find it missing, not the real one (a real `obexd` started
/// by a test once took the place of the user's own profiles).
#[tokio::test]
async fn the_private_bus_has_no_services_to_start() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let client = bus.connect().await;
    let names: Vec<String> = zbus::Proxy::new(
        &client,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .await
    .unwrap()
    .call("ListActivatableNames", &())
    .await
    .unwrap();
    assert_eq!(names, ["org.freedesktop.DBus"]);
}
