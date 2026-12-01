//! Integration test: `sysdeck-core`'s client against `ProcessesService` on a private bus,
//! first behind a scripted authorizer, then behind the real polkit client and a fake polkit.

mod common;

use std::sync::{Arc, Mutex};

use common::{AllowAll, CountingList, Scripted};
use sysdeck_authz::{AuthError, Authorizer, PolkitAuthorizer};
use sysdeck_core::{
    daemon::fetch_processes,
    host::process::{ProcessSnapshot, RawProcess},
    wire::{ACTION_PROCESSES_LIST_ALL, DAEMON_NAME, DAEMON_PATH},
};
use sysdeck_testutil::{PrivateBus, serve_polkit};
use sysdeckd::process_service::ProcessesService;
use zbus::{Connection, fdo};

fn snapshot() -> ProcessSnapshot {
    let process = |pid, user: &str, unit: Option<&str>| RawProcess {
        io: None,
        pid,
        parent: 1,
        name: format!("p{pid}"),
        command: format!("/bin/p{pid} --flag"),
        state: 'S',
        threads: 2,
        user: user.into(),
        cpu_ticks: u64::from(pid) * 10,
        start_ticks: 500,
        nice: 0,
        resident_bytes: 4096,
        unit: unit.map(str::to_owned),
        cgroup: unit.map_or_else(String::new, |unit| format!("/system.slice/{unit}")),
    };
    ProcessSnapshot {
        processes: vec![
            process(1, "root", Some("init.scope")),
            process(20, "alice", None),
        ],
        machine_ticks: 99_000,
        cores: 4,
    }
}

/// The service on its own bus behind `authorizer`; keep the returned values alive.
async fn daemon<A>(authorizer: A) -> (PrivateBus, Connection, Connection, Arc<Mutex<usize>>)
where
    A: Authorizer + Send + Sync + 'static,
{
    let reads = Arc::new(Mutex::new(0));
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(
            DAEMON_PATH,
            ProcessesService::new(CountingList(reads.clone(), snapshot()), authorizer),
        )
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    (bus, server, client, reads)
}

fn fdo_error(error: zbus::Error) -> fdo::Error {
    match error {
        zbus::Error::FDO(e) => *e,
        other => panic!("not a D-Bus error: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_whole_machine_arrives_intact_over_dbus() {
    let (_bus, _server, client, reads) = daemon(AllowAll).await;

    let got = fetch_processes(&client, false).await.unwrap();

    assert_eq!(got, snapshot());
    assert_eq!(*reads.lock().unwrap(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_caller_the_action_and_the_interactive_flag_reach_the_authorizer() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let (_bus, _server, client, _reads) = daemon(authorizer).await;

    fetch_processes(&client, false).await.unwrap();
    fetch_processes(&client, true).await.unwrap();

    let caller = client.unique_name().unwrap().to_string();
    let action = ACTION_PROCESSES_LIST_ALL.to_owned();
    assert_eq!(
        *asked.lock().unwrap(),
        [
            (caller.clone(), action.clone(), false),
            (caller, action, true)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_reaches_the_client_as_its_dbus_error_and_no_process_is_read() {
    let cases = [
        (AuthError::NotAuthorized, "AccessDenied"),
        (
            AuthError::AuthenticationRequired,
            "InteractiveAuthorizationRequired",
        ),
        (AuthError::Failed("no polkit".into()), "Failed"),
    ];
    for (refusal, expected) in cases {
        let (_bus, _server, client, reads) = daemon(Scripted::new(Err(refusal))).await;

        let error = fdo_error(fetch_processes(&client, false).await.unwrap_err());

        let got = match error {
            fdo::Error::AccessDenied(_) => "AccessDenied",
            fdo::Error::InteractiveAuthorizationRequired(_) => "InteractiveAuthorizationRequired",
            fdo::Error::Failed(_) => "Failed",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(got, expected);
        assert_eq!(
            *reads.lock().unwrap(),
            0,
            "{expected}: the processes were read"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn polkit_is_asked_about_listing_every_processes_with_the_flag_of_the_call() {
    let bus = PrivateBus::start();
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let reads = Arc::new(Mutex::new(0));
    let _server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(
            DAEMON_PATH,
            ProcessesService::new(
                CountingList(reads.clone(), snapshot()),
                PolkitAuthorizer::new(bus.connect().await),
            ),
        )
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;

    fetch_processes(&client, false).await.unwrap();
    fetch_processes(&client, true).await.unwrap();

    let seen: Vec<(String, u32)> = asked
        .lock()
        .unwrap()
        .iter()
        .map(|a| (a.action.clone(), a.flags))
        .collect();
    let action = ACTION_PROCESSES_LIST_ALL.to_owned();
    assert_eq!(
        seen,
        [(action.clone(), 0), (action, 1)],
        "1 is AllowUserInteraction"
    );
}
