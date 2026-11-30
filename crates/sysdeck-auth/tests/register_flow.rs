//! Integration test: registering the agent with a fake polkit on a private bus.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_auth::{AGENT_PATH, RegisterError, SystemHelper, register, serve, unregister};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, OwnedVariant, fdo, interface};

/// One call the fake polkit received.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    method: &'static str,
    kind: String,
    pid: u32,
    start_time: u64,
    locale: String,
    path: String,
}

struct FakePolkit {
    /// An agent is registered already, so registering another fails.
    taken: bool,
    calls: Arc<Mutex<Vec<Call>>>,
}

impl FakePolkit {
    fn note(
        &self,
        method: &'static str,
        subject: (String, HashMap<String, OwnedVariant>),
        locale: String,
        path: String,
    ) {
        let (kind, details) = subject;
        let number = |key: &str| details.get(key).cloned();
        self.calls.lock().unwrap().push(Call {
            method,
            kind,
            pid: number("pid").and_then(|v| u32::try_from(v).ok()).unwrap(),
            start_time: number("start-time")
                .and_then(|v| u64::try_from(v).ok())
                .unwrap(),
            locale,
            path,
        });
    }
}

#[interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl FakePolkit {
    fn register_authentication_agent(
        &self,
        subject: (String, HashMap<String, OwnedVariant>),
        locale: String,
        object_path: String,
    ) -> fdo::Result<()> {
        self.note("register", subject, locale, object_path);
        if self.taken {
            return Err(fdo::Error::Failed(
                "An authentication agent already exists for the given subject".into(),
            ));
        }
        Ok(())
    }

    fn unregister_authentication_agent(
        &self,
        subject: (String, HashMap<String, OwnedVariant>),
        object_path: String,
    ) {
        self.note("unregister", subject, String::new(), object_path);
    }
}

async fn polkit(bus: &PrivateBus, taken: bool) -> (Connection, Arc<Mutex<Vec<Call>>>) {
    let calls = Arc::new(Mutex::new(vec![]));
    let fake = FakePolkit {
        taken,
        calls: calls.clone(),
    };
    let conn = bus
        .builder()
        .name("org.freedesktop.PolicyKit1")
        .serve_at("/org/freedesktop/PolicyKit1/Authority", fake)
        .build()
        .await
        .unwrap();
    (conn, calls)
}

/// Our own start time, as `/proc/self/stat` gives it: field 22, counted after the name.
fn own_start_time() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let after_name = &stat[stat.rfind(')').unwrap() + 1..];
    after_name
        .split_whitespace()
        .nth(19)
        .unwrap()
        .parse()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_registers_for_its_own_process_at_its_own_path() {
    let bus = PrivateBus::start();
    let (_polkit, calls) = polkit(&bus, false).await;
    let client = bus.connect().await;

    register(&client, "es_ES.UTF-8").await.unwrap();

    assert_eq!(
        *calls.lock().unwrap(),
        [Call {
            method: "register",
            kind: "unix-process".into(),
            pid: std::process::id(),
            start_time: own_start_time(),
            locale: "es_ES.UTF-8".into(),
            path: AGENT_PATH.into(),
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_desktop_agent_that_is_already_there_is_reported_as_such() {
    let bus = PrivateBus::start();
    let (_polkit, _calls) = polkit(&bus, true).await;
    let client = bus.connect().await;

    let error = register(&client, "en_US.UTF-8").await.unwrap_err();

    assert!(
        matches!(error, RegisterError::AlreadyRegistered(_)),
        "{error:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_polkit_registering_fails() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;

    let error = register(&client, "en_US.UTF-8").await.unwrap_err();

    assert!(matches!(error, RegisterError::Failed(_)), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn unregistering_names_the_same_subject_and_path() {
    let bus = PrivateBus::start();
    let (_polkit, calls) = polkit(&bus, false).await;
    let client = bus.connect().await;

    unregister(&client).await.unwrap();

    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (
            calls[0].method,
            calls[0].kind.as_str(),
            calls[0].pid,
            calls[0].path.as_str()
        ),
        ("unregister", "unix-process", std::process::id(), AGENT_PATH)
    );
    assert_eq!(calls[0].start_time, own_start_time());
}

#[tokio::test(flavor = "multi_thread")]
async fn unregistering_without_polkit_fails() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    assert!(matches!(
        unregister(&client).await,
        Err(RegisterError::Failed(_))
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn serving_puts_the_agent_on_the_bus_and_registers_it() {
    let bus = PrivateBus::start();
    let (_polkit, calls) = polkit(&bus, false).await;
    let agent = bus.connect().await;

    let _asks = serve(&agent, SystemHelper::default(), "es_ES.UTF-8")
        .await
        .unwrap();

    let first = {
        let calls = calls.lock().unwrap();
        (calls[0].method, calls[0].locale.clone())
    };
    assert_eq!(first, ("register", "es_ES.UTF-8".to_owned()));
    // The object answers on the bus: cancelling a request nobody is serving is a no-op.
    let polkit_side = bus.connect().await;
    polkit_side
        .call_method(
            Some(agent.unique_name().unwrap().to_string()),
            AGENT_PATH,
            Some("org.freedesktop.PolicyKit1.AuthenticationAgent"),
            "CancelAuthentication",
            &("nothing",),
        )
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn serving_next_to_a_desktop_agent_reports_it() {
    let bus = PrivateBus::start();
    let (_polkit, _calls) = polkit(&bus, true).await;
    let agent = bus.connect().await;

    let error = serve(&agent, SystemHelper::default(), "en_US.UTF-8")
        .await
        .unwrap_err();

    assert!(
        matches!(error, RegisterError::AlreadyRegistered(_)),
        "{error:?}"
    );
}
