//! Integration test: `FirewallService` guarded by the real `PolkitAuthorizer`, with a
//! fake polkit on the same private bus.

mod common;

use std::sync::{Arc, Mutex};

use common::Counting;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::{
    daemon::fetch_rules,
    wire::{ACTION_FIREWALL_READ, DAEMON_NAME, DAEMON_PATH},
};
use sysdeck_testutil::{Asked, PrivateBus, serve_polkit};
use sysdeckd::service::FirewallService;
use zbus::{Connection, fdo};

/// The daemon on `bus`, asking polkit over its own connection; keep the result alive.
async fn daemon(bus: &PrivateBus) -> (Connection, Arc<Mutex<usize>>) {
    let reads = Arc::new(Mutex::new(0));
    let polkit = PolkitAuthorizer::new(bus.connect().await);
    let server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(
            DAEMON_PATH,
            FirewallService::new(Counting(reads.clone()), polkit),
        )
        .build()
        .await
        .unwrap();
    (server, reads)
}

fn fdo_error(error: zbus::Error) -> fdo::Error {
    match error {
        zbus::Error::FDO(e) => *e,
        other => panic!("not a D-Bus error: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_caller_gets_the_rules_and_polkit_is_asked_about_it() {
    let bus = PrivateBus::start();
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let (_server, reads) = daemon(&bus).await;
    let client = bus.connect().await;

    assert!(fetch_rules(&client, false).await.unwrap().is_empty());

    assert_eq!(*reads.lock().unwrap(), 1);
    let caller = client.unique_name().unwrap().to_string();
    assert_eq!(
        *asked.lock().unwrap(),
        [Asked {
            subject_kind: "system-bus-name".into(),
            caller,
            action: ACTION_FIREWALL_READ.into(),
            flags: 0,
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_interactive_call_lets_polkit_ask_the_user() {
    let bus = PrivateBus::start();
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let (_server, _reads) = daemon(&bus).await;
    let client = bus.connect().await;

    fetch_rules(&client, false).await.unwrap();
    fetch_rules(&client, true).await.unwrap();

    let flags: Vec<u32> = asked.lock().unwrap().iter().map(|a| a.flags).collect();
    assert_eq!(flags, [0, 1], "1 is AllowUserInteraction");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_that_could_authenticate_is_told_so_and_no_rules_are_read() {
    let bus = PrivateBus::start();
    let (_polkit, _asked) = serve_polkit(&bus, (false, true)).await;
    let (_server, reads) = daemon(&bus).await;
    let client = bus.connect().await;

    let error = fdo_error(fetch_rules(&client, false).await.unwrap_err());

    assert!(
        matches!(error, fdo::Error::InteractiveAuthorizationRequired(_)),
        "{error:?}"
    );
    assert_eq!(*reads.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_caller_gets_access_denied_and_no_rules_are_read() {
    let bus = PrivateBus::start();
    let (_polkit, _asked) = serve_polkit(&bus, (false, false)).await;
    let (_server, reads) = daemon(&bus).await;
    let client = bus.connect().await;

    let error = fdo_error(fetch_rules(&client, true).await.unwrap_err());

    assert!(matches!(error, fdo::Error::AccessDenied(_)), "{error:?}");
    assert_eq!(*reads.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_polkit_the_call_fails_closed() {
    let bus = PrivateBus::start();
    let (_server, reads) = daemon(&bus).await;
    let client = bus.connect().await;

    let error = fdo_error(fetch_rules(&client, false).await.unwrap_err());

    assert!(matches!(error, fdo::Error::Failed(_)), "{error:?}");
    assert_eq!(*reads.lock().unwrap(), 0);
}
