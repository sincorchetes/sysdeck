//! Integration test: `ZbusSystemd::limit` against a fake `org.freedesktop.systemd1` on a
//! private bus, which records the properties it is asked to set and with which flags.

use std::sync::{Arc, Mutex};

use sysdeck_core::{
    dbus::{UnitError, ZbusSystemd},
    limit::{Limit, LimitKind},
};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedVariant, fdo, interface, message::Flags, message::Header};

const ROOT: &str = "/org/freedesktop/systemd1";

/// One recorded call: the unit, whether it was asked to be runtime only, each property
/// with its value, and whether the caller said it can wait for the user to authenticate.
type Call = (String, bool, Vec<(String, u64)>, bool);

struct FakeManager {
    calls: Arc<Mutex<Vec<Call>>>,
    answer: fdo::Result<()>,
}

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn set_unit_properties(
        &self,
        name: &str,
        runtime: bool,
        properties: Vec<(String, OwnedVariant)>,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        let interactive = header
            .primary()
            .flags()
            .contains(Flags::ALLOW_INTERACTIVE_AUTH);
        let properties = properties
            .into_iter()
            .map(|(key, value)| (key, u64::try_from(value).unwrap()))
            .collect();
        self.calls
            .lock()
            .unwrap()
            .push((name.into(), runtime, properties, interactive));
        self.answer.clone()
    }
}

async fn rig(
    answer: fdo::Result<()>,
) -> (
    PrivateBus,
    zbus::Connection,
    ZbusSystemd,
    Arc<Mutex<Vec<Call>>>,
) {
    let calls = Arc::<Mutex<Vec<Call>>>::default();
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(
            ROOT,
            FakeManager {
                calls: calls.clone(),
                answer,
            },
        )
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);
    (bus, server, client, calls)
}

fn limit(kind: LimitKind, value: Option<u64>) -> Limit {
    Limit::new(kind, value).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_limit_is_one_property_of_the_running_unit_and_never_written_down() {
    let (_bus, _server, client, calls) = rig(Ok(())).await;
    let cases = [
        (limit(LimitKind::CpuWeight, Some(200)), "CPUWeight", 200),
        (limit(LimitKind::IoWeight, Some(50)), "IOWeight", 50),
        (
            limit(LimitKind::MemoryMax, Some(2 << 30)),
            "MemoryMax",
            2 << 30,
        ),
        (
            limit(LimitKind::MemoryHigh, Some(1 << 30)),
            "MemoryHigh",
            1 << 30,
        ),
        (limit(LimitKind::TasksMax, Some(512)), "TasksMax", 512),
    ];
    for (limit, property, value) in cases {
        calls.lock().unwrap().clear();

        client.limit("a.service", limit, true).await.unwrap();

        let want: Call = (
            "a.service".into(),
            true,
            vec![(property.into(), value)],
            true,
        );
        assert_eq!(*calls.lock().unwrap(), [want], "{property}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn taking_a_limit_off_sends_systemds_marker_for_not_set() {
    let (_bus, _server, client, calls) = rig(Ok(())).await;

    client
        .limit("a.slice", limit(LimitKind::MemoryMax, None), true)
        .await
        .unwrap();

    assert_eq!(
        calls.lock().unwrap()[0].2,
        [("MemoryMax".to_owned(), u64::MAX)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn polkit_may_ask_for_a_password_only_when_the_call_is_interactive() {
    let (_bus, _server, client, calls) = rig(Ok(())).await;
    let tasks = limit(LimitKind::TasksMax, Some(100));

    client.limit("a.scope", tasks, true).await.unwrap();
    client.limit("a.scope", tasks, false).await.unwrap();

    let asked: Vec<bool> = calls.lock().unwrap().iter().map(|c| c.3).collect();
    assert_eq!(asked, [true, false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn whatever_owns_a_cgroup_can_be_limited_and_nothing_else_reaches_systemd() {
    let (_bus, _server, client, calls) = rig(Ok(())).await;
    let cpu = limit(LimitKind::CpuWeight, Some(100));

    for unit in ["a.service", "a.scope", "a.slice"] {
        client.limit(unit, cpu, true).await.unwrap();
    }
    for unit in ["a.socket", "a.timer", "odd"] {
        assert_eq!(
            client.limit(unit, cpu, true).await,
            Err(UnitError::NotOffered)
        );
    }

    assert_eq!(calls.lock().unwrap().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answers_of_systemd_become_what_the_user_needs_to_know() {
    let (_bus, _server, client, _calls) = rig(Err(fdo::Error::AccessDenied("no".into()))).await;

    let result = client
        .limit("a.service", limit(LimitKind::CpuWeight, Some(10)), true)
        .await;

    assert_eq!(result, Err(UnitError::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_systemd_on_the_bus_it_is_a_failure_that_says_why() {
    let bus = PrivateBus::start(); // nobody owns org.freedesktop.systemd1
    let client = ZbusSystemd::new(bus.connect().await);

    let result = client
        .limit("a.service", limit(LimitKind::TasksMax, Some(1)), true)
        .await;

    assert!(matches!(result, Err(UnitError::Failed(_))), "{result:?}");
}
