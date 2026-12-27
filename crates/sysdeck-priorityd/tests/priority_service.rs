//! Integration test: `sysdeck-core`'s client against `PriorityService` on a private bus,
//! with a scripted authorizer, a fake reprioritizer and a journal the test reads back.

mod common;

use std::sync::{Arc, Mutex};

use common::{Lines, fdo_error, kind, own_uid, serve};
use sysdeck_authz::{
    AuthError, PolkitAuthorizer,
    testing::{AllowAll, Scripted},
};
use sysdeck_core::{
    daemon::set_priority,
    host::priority::{Nice, PriorityError},
    wire::{ACTION_PROCESSES_SET_PRIORITY, PRIORITY_NAME, PRIORITY_PATH},
};
use sysdeck_priorityd::reprioritizer::Reprioritizer;
use sysdeck_testutil::{PrivateBus, serve_polkit};
use zbus::Connection;

type Calls = Arc<Mutex<Vec<(u32, u64, i32)>>>;

/// A reprioritizer that changes nothing: it records what it is asked and answers `result`.
struct Fake {
    result: Result<(), PriorityError>,
    calls: Calls,
}

impl Reprioritizer for Fake {
    fn set(&self, pid: u32, start_ticks: u64, nice: Nice) -> Result<(), PriorityError> {
        self.calls
            .lock()
            .unwrap()
            .push((pid, start_ticks, nice.value()));
        self.result.clone()
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    calls: Calls,
    lines: Lines,
}

impl Rig {
    async fn start<A>(authorizer: A, result: Result<(), PriorityError>) -> Self
    where
        A: sysdeck_authz::Authorizer + Send + Sync + 'static,
    {
        let calls = Calls::default();
        let reprioritizer = Fake {
            result,
            calls: calls.clone(),
        };
        let bus = PrivateBus::start();
        let (server, lines) = serve(&bus, reprioritizer, authorizer).await;
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            calls,
            lines,
        }
    }

    async fn set(&self, pid: u32, nice: Nice, interactive: bool) -> zbus::Result<()> {
        set_priority(&self.client, pid, 777, nice, interactive).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_request_reaches_the_reprioritizer_and_is_written_down() {
    let rig = Rig::start(AllowAll, Ok(())).await;

    rig.set(31337, Nice::ALL[0], false).await.unwrap();

    assert_eq!(*rig.calls.lock().unwrap(), [(31337, 777, -20)]);
    let lines = rig.lines.lock().unwrap().clone();
    let want = format!(
        "uid {} asked \"nice -20\" for pid 31337 (?): done",
        own_uid()
    );
    assert_eq!(lines, [want]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_caller_the_action_and_the_interactive_flag_reach_the_authorizer() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start(authorizer, Ok(())).await;

    rig.set(31337, Nice::ALL[4], false).await.unwrap();
    rig.set(31337, Nice::ALL[4], true).await.unwrap();

    // The question says which process and which niceness, and those are the words that the
    // message of the action has: polkit shows a `$(key)` it is not given as it is written.
    let told = told.lock().unwrap();
    let said: Vec<(&str, &str)> = told[0].pairs().collect();
    let nice = Nice::ALL[4].value().to_string();
    assert_eq!(said, [("pid", "31337"), ("nice", nice.as_str())]);
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    assert_eq!(
        sysdeck_testutil::message_keys(policy, ACTION_PROCESSES_SET_PRIORITY),
        ["nice", "pid"]
    );

    let caller = rig.client.unique_name().unwrap().to_string();
    let action = ACTION_PROCESSES_SET_PRIORITY.to_owned();
    assert_eq!(
        *asked.lock().unwrap(),
        [
            (caller.clone(), action.clone(), false),
            (caller, action, true)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_reaches_the_client_as_its_dbus_error_and_nothing_is_changed() {
    let cases = [
        (AuthError::NotAuthorized, "AccessDenied"),
        (
            AuthError::AuthenticationRequired,
            "InteractiveAuthorizationRequired",
        ),
        (AuthError::Failed("no polkit".into()), "Failed"),
    ];
    for (refusal, expected) in cases {
        let rig = Rig::start(Scripted::new(Err(refusal)), Ok(())).await;

        let error = fdo_error(rig.set(31337, Nice::ALL[0], false).await.unwrap_err());

        assert_eq!(kind(&error), expected);
        assert!(rig.calls.lock().unwrap().is_empty(), "{expected}: it set");
        let lines = rig.lines.lock().unwrap().clone();
        assert!(lines[0].contains("refused"), "{lines:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_niceness_that_is_not_on_the_list_is_refused_before_anything_else() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Ok(())).await;

    let reply = rig
        .client
        .call_method(
            Some(PRIORITY_NAME),
            PRIORITY_PATH,
            Some(PRIORITY_NAME),
            "SetNice",
            &(31337_u32, 777_u64, -7_i32, true),
        )
        .await;

    assert_eq!(kind(&fdo_error(reply.unwrap_err())), "InvalidArgs");
    assert!(asked.lock().unwrap().is_empty(), "no password for that");
    assert!(rig.calls.lock().unwrap().is_empty());
    let lines = rig.lines.lock().unwrap().clone();
    assert!(
        lines[0].contains("\"nice -7\"") && lines[0].contains("refused"),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_goes_wrong_when_changing_reaches_the_client_as_its_dbus_error() {
    let cases = [
        (PriorityError::Gone, "UnixProcessIdUnknown"),
        (PriorityError::NotPermitted, "Failed"),
        (PriorityError::Failed("boom".into()), "Failed"),
    ];
    for (failure, expected) in cases {
        let rig = Rig::start(AllowAll, Err(failure)).await;

        let error = fdo_error(rig.set(31337, Nice::ALL[5], false).await.unwrap_err());

        assert_eq!(kind(&error), expected);
        let lines = rig.lines.lock().unwrap().clone();
        assert!(lines[0].contains("refused"), "{lines:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn polkit_is_asked_about_the_change_with_the_flag_of_the_call() {
    let bus = PrivateBus::start();
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let reprioritizer = Fake {
        result: Ok(()),
        calls: Calls::default(),
    };
    let authorizer = PolkitAuthorizer::new(bus.connect().await);
    let (_server, _lines) = serve(&bus, reprioritizer, authorizer).await;
    let client = bus.connect().await;

    set_priority(&client, 31337, 777, Nice::ALL[5], false)
        .await
        .unwrap();
    set_priority(&client, 31337, 777, Nice::ALL[5], true)
        .await
        .unwrap();

    let seen: Vec<(String, u32)> = asked
        .lock()
        .unwrap()
        .iter()
        .map(|a| (a.action.clone(), a.flags))
        .collect();
    let action = ACTION_PROCESSES_SET_PRIORITY.to_owned();
    assert_eq!(
        seen,
        [(action.clone(), 0), (action, 1)],
        "1 is AllowUserInteraction"
    );
}
