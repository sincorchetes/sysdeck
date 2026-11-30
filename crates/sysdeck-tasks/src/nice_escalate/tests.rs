use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{fdo, interface};

use super::*;

fn fdo_error(e: fdo::Error) -> Error {
    Error::FDO(Box::new(e))
}

#[test]
fn each_answer_of_the_service_means_what_the_user_needs_to_know() {
    let cases = [
        (
            fdo::Error::UnixProcessIdUnknown("x".into()),
            PriorityError::Gone,
        ),
        (fdo::Error::AccessDenied("x".into()), PriorityError::Denied),
        (
            fdo::Error::InteractiveAuthorizationRequired("x".into()),
            PriorityError::Denied,
        ),
        (
            fdo::Error::ServiceUnknown("x".into()),
            PriorityError::NotPermitted,
        ),
        (
            fdo::Error::NameHasNoOwner("x".into()),
            PriorityError::NotPermitted,
        ),
    ];
    for (error, want) in cases {
        assert_eq!(error_of(&fdo_error(error)), want);
    }
}

#[test]
fn anything_else_keeps_its_message() {
    for error in [
        fdo_error(fdo::Error::Failed("boom".into())),
        fdo_error(fdo::Error::InvalidArgs("odd".into())),
        Error::Failure("odd".into()),
    ] {
        let got = error_of(&error);
        let text = error.to_string();
        assert_eq!(got, PriorityError::Failed(text));
    }
}

/// One recorded call: pid, start ticks, niceness, interactive flag.
type Call = (u32, u64, i32, bool);

/// A priority service that answers `Err(error)` or `Ok`, and remembers the call.
struct Fake {
    answer: Result<(), fdo::Error>,
    seen: Arc<Mutex<Vec<Call>>>,
}

#[interface(name = "org.sysdeck.Priority1")]
impl Fake {
    fn set_nice(
        &self,
        pid: u32,
        start_ticks: u64,
        nice: i32,
        interactive: bool,
    ) -> fdo::Result<()> {
        self.seen
            .lock()
            .unwrap()
            .push((pid, start_ticks, nice, interactive));
        self.answer.clone()
    }
}

fn target() -> Target {
    Target {
        pid: 31337,
        start_ticks: 777,
        name: "nginx".into(),
    }
}

async fn serve(
    bus: &PrivateBus,
    answer: Result<(), fdo::Error>,
) -> (zbus::Connection, Arc<Mutex<Vec<Call>>>) {
    let seen = Arc::<Mutex<Vec<Call>>>::default();
    let server = bus
        .builder()
        .name("org.sysdeck.Priority1")
        .serve_at(
            "/org/sysdeck/Priority1",
            Fake {
                answer,
                seen: Arc::clone(&seen),
            },
        )
        .build()
        .await
        .unwrap();
    (server, seen)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_request_names_the_process_by_pid_and_start_time_and_may_ask_for_a_password() {
    let bus = PrivateBus::start();
    let (_server, seen) = serve(&bus, Ok(())).await;
    let client = bus.connect().await;

    let result = through(&client, &target(), Nice::ALL[0]).await;

    assert_eq!(result, Ok(()));
    assert_eq!(*seen.lock().unwrap(), [(31337, 777, -20, true)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_the_service_becomes_the_outcome() {
    let bus = PrivateBus::start();
    let (_server, _seen) = serve(&bus, Err(fdo::Error::AccessDenied("no".into()))).await;
    let client = bus.connect().await;

    let result = through(&client, &target(), Nice::ALL[1]).await;

    assert_eq!(result, Err(PriorityError::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_service_on_the_bus_it_is_not_permitted() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;

    let result = through(&client, &target(), Nice::ALL[1]).await;

    assert_eq!(result, Err(PriorityError::NotPermitted));
}
