use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{fdo, interface, message::Flags, message::Header};

use super::*;
use sysdeck_core::limit::Limit;

/// A systemd that answers `StopUnit` with `answer` and remembers the call.
struct Fake {
    answer: fdo::Result<()>,
    seen: Arc<Mutex<Vec<(String, bool)>>>,
}

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl Fake {
    fn stop_unit(
        &self,
        name: &str,
        _mode: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<zbus::OwnedObjectPath> {
        let interactive = header
            .primary()
            .flags()
            .contains(Flags::ALLOW_INTERACTIVE_AUTH);
        self.seen.lock().unwrap().push((name.into(), interactive));
        self.answer
            .clone()
            .map(|()| "/org/freedesktop/systemd1/job/1".try_into().unwrap())
    }

    /// Remembers the unit as `name property`, so a limit is told from a stop.
    fn set_unit_properties(
        &self,
        name: &str,
        runtime: bool,
        properties: Vec<(String, zbus::OwnedVariant)>,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        let interactive = header
            .primary()
            .flags()
            .contains(Flags::ALLOW_INTERACTIVE_AUTH);
        let property = properties
            .first()
            .map(|(key, _)| key.as_str())
            .unwrap_or("");
        let seen = format!("{name} {property} runtime={runtime}");
        self.seen.lock().unwrap().push((seen, interactive));
        self.answer.clone()
    }
}

fn target() -> UnitTarget {
    UnitTarget {
        name: "nginx.service".into(),
        user: false,
    }
}

async fn serve(
    bus: &PrivateBus,
    answer: fdo::Result<()>,
) -> (zbus::Connection, Arc<Mutex<Vec<(String, bool)>>>) {
    let seen = Arc::<Mutex<Vec<(String, bool)>>>::default();
    let server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(
            "/org/freedesktop/systemd1",
            Fake {
                answer,
                seen: seen.clone(),
            },
        )
        .build()
        .await
        .unwrap();
    (server, seen)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_request_names_the_unit_and_may_ask_for_a_password() {
    let bus = PrivateBus::start();
    let (_server, seen) = serve(&bus, Ok(())).await;
    let systemd = ZbusSystemd::new(bus.connect().await);

    let result = through(&systemd, &target(), Change::Action(UnitAction::Stop)).await;

    assert_eq!(result, Ok(()));
    assert_eq!(*seen.lock().unwrap(), [("nginx.service".to_owned(), true)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_systemd_becomes_the_outcome() {
    let bus = PrivateBus::start();
    let (_server, _seen) = serve(&bus, Err(fdo::Error::AccessDenied("no".into()))).await;
    let systemd = ZbusSystemd::new(bus.connect().await);

    let result = through(&systemd, &target(), Change::Action(UnitAction::Stop)).await;

    assert_eq!(result, Err(UnitError::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_action_that_does_not_fit_the_unit_never_reaches_systemd() {
    let bus = PrivateBus::start();
    let (_server, seen) = serve(&bus, Ok(())).await;
    let systemd = ZbusSystemd::new(bus.connect().await);
    let slice = UnitTarget {
        name: "user.slice".into(),
        user: false,
    };

    let result = through(&systemd, &slice, Change::Action(UnitAction::Stop)).await;

    assert_eq!(result, Err(UnitError::NotOffered));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_limit_is_asked_as_a_property_of_the_running_unit_and_may_ask_for_a_password() {
    let bus = PrivateBus::start();
    let (_server, seen) = serve(&bus, Ok(())).await;
    let systemd = ZbusSystemd::new(bus.connect().await);
    let limit = Limit::parse("mem 2G").unwrap();

    let result = through(&systemd, &target(), Change::Limit(limit)).await;

    assert_eq!(result, Ok(()));
    assert_eq!(
        *seen.lock().unwrap(),
        [("nginx.service MemoryMax runtime=true".to_owned(), true)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_a_limit_becomes_the_outcome_too() {
    let bus = PrivateBus::start();
    let (_server, _seen) = serve(&bus, Err(fdo::Error::AccessDenied("no".into()))).await;
    let systemd = ZbusSystemd::new(bus.connect().await);

    let result = through(
        &systemd,
        &target(),
        Change::Limit(Limit::parse("cpu 50").unwrap()),
    )
    .await;

    assert_eq!(result, Err(UnitError::Denied));
}

#[test]
fn the_target_of_a_unit_is_its_name_and_the_systemd_that_has_it() {
    let unit = UnitUsage {
        name: "app.slice".into(),
        user: true,
        ..UnitUsage::default()
    };

    assert_eq!(
        UnitTarget::of(&unit),
        UnitTarget {
            name: "app.slice".into(),
            user: true
        }
    );
}
