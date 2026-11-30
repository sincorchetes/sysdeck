use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;

fn fdo_error(e: fdo::Error) -> Error {
    Error::FDO(Box::new(e))
}

#[test]
fn each_answer_of_the_service_means_what_the_user_needs_to_know() {
    let cases = [
        (
            fdo::Error::UnixProcessIdUnknown("x".into()),
            SignalError::Gone,
        ),
        (fdo::Error::InvalidArgs("x".into()), SignalError::Protected),
        (fdo::Error::AccessDenied("x".into()), SignalError::Denied),
        (
            fdo::Error::InteractiveAuthorizationRequired("x".into()),
            SignalError::Denied,
        ),
        (
            fdo::Error::ServiceUnknown("x".into()),
            SignalError::NotPermitted,
        ),
        (
            fdo::Error::NameHasNoOwner("x".into()),
            SignalError::NotPermitted,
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
        Error::Failure("odd".into()),
    ] {
        let got = error_of(&error);
        let text = error.to_string();
        assert_eq!(got, SignalError::Failed(text));
    }
}

/// One recorded call: pid, start ticks, signal name, interactive flag.
type Call = (u32, u64, String, bool);

/// A signals service that answers `Err(error)` or `Ok`, and remembers the call.
struct Fake {
    answer: Result<(), fdo::Error>,
    seen: std::sync::Arc<std::sync::Mutex<Vec<Call>>>,
}

#[interface(name = "org.sysdeck.Signals1")]
impl Fake {
    fn send(&self, pid: u32, start_ticks: u64, signal: &str, interactive: bool) -> fdo::Result<()> {
        self.seen
            .lock()
            .unwrap()
            .push((pid, start_ticks, signal.into(), interactive));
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

#[tokio::test(flavor = "multi_thread")]
async fn the_request_names_the_process_by_pid_and_start_time_and_may_ask_for_a_password() {
    let bus = PrivateBus::start();
    let seen = Default::default();
    let _server = bus
        .builder()
        .name("org.sysdeck.Signals1")
        .serve_at(
            "/org/sysdeck/Signals1",
            Fake {
                answer: Ok(()),
                seen: std::sync::Arc::clone(&seen),
            },
        )
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;

    let result = through(&client, &target(), Signal::Kill).await;

    assert_eq!(result, Ok(()));
    assert_eq!(
        *seen.lock().unwrap(),
        [(31337, 777, "SIGKILL".to_owned(), true)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_the_service_becomes_the_outcome() {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.sysdeck.Signals1")
        .serve_at(
            "/org/sysdeck/Signals1",
            Fake {
                answer: Err(fdo::Error::AccessDenied("no".into())),
                seen: Default::default(),
            },
        )
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;

    let result = through(&client, &target(), Signal::Term).await;

    assert_eq!(result, Err(SignalError::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_service_on_the_bus_it_is_not_permitted() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;

    let result = through(&client, &target(), Signal::Term).await;

    assert_eq!(result, Err(SignalError::NotPermitted));
}
