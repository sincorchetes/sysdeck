//! Integration test: `DbusMachine` against a fake `org.sysdeck.Processes1` service (or
//! none at all) on a private bus.

use std::sync::{Arc, Mutex};

use sysdeck_core::{
    host::process::{ProcessSnapshot, RawProcess},
    process_wire::SnapshotDto,
    wire::{DAEMON_NAME, DAEMON_PATH},
};
use sysdeck_tasks::{
    ScopeNote,
    job::{DbusMachine, Machine},
};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, fdo, interface};

#[derive(Clone, Copy)]
enum Answer {
    Processes,
    NeedsAuthentication,
    Refused,
    Broken,
}

/// A fake service: what it answers, and the `interactive` flag of every call it got.
struct FakeProcesses(Answer, Arc<Mutex<Vec<bool>>>);

fn snapshot() -> ProcessSnapshot {
    ProcessSnapshot {
        processes: vec![RawProcess {
            pid: 7,
            name: "sshd".into(),
            state: 'S',
            user: "root".into(),
            unit: Some("sshd.service".into()),
            ..RawProcess::default()
        }],
        machine_ticks: 5000,
        cores: 2,
    }
}

#[interface(name = "org.sysdeck.Processes1")]
impl FakeProcesses {
    fn list(&self, interactive: bool) -> fdo::Result<SnapshotDto> {
        self.1.lock().unwrap().push(interactive);
        match self.0 {
            Answer::Processes => Ok(SnapshotDto::from(&snapshot())),
            Answer::NeedsAuthentication => Err(fdo::Error::InteractiveAuthorizationRequired(
                "authenticate".into(),
            )),
            Answer::Refused => Err(fdo::Error::AccessDenied("no".into())),
            Answer::Broken => Err(fdo::Error::Failed("netlink down".into())),
        }
    }
}

/// The fake service on `bus`, and the flag of each call it will receive.
async fn serve(bus: &PrivateBus, answer: Answer) -> (Connection, Arc<Mutex<Vec<bool>>>) {
    let calls = Arc::new(Mutex::new(vec![]));
    let server = bus
        .builder()
        .name(DAEMON_NAME)
        .serve_at(DAEMON_PATH, FakeProcesses(answer, calls.clone()))
        .build()
        .await
        .unwrap();
    (server, calls)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_machines_processes_arrive_and_the_interactive_flag_goes_with_each_call() {
    let bus = PrivateBus::start();
    let (_server, calls) = serve(&bus, Answer::Processes).await;
    let mut machine = DbusMachine::over(bus.connect().await);

    let first = machine.processes(true).await.unwrap();
    let second = machine.processes(false).await.unwrap();

    assert_eq!(first, snapshot());
    assert_eq!(second, snapshot());
    assert_eq!(*calls.lock().unwrap(), [true, false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_way_the_service_can_refuse_becomes_what_the_user_can_do_about_it() {
    let cases = [
        (
            Answer::NeedsAuthentication,
            ScopeNote::AuthenticationRequired,
        ),
        (Answer::Refused, ScopeNote::Denied),
    ];
    for (answer, expected) in cases {
        let bus = PrivateBus::start();
        let (_server, _calls) = serve(&bus, answer).await;
        let mut machine = DbusMachine::over(bus.connect().await);

        assert_eq!(machine.processes(false).await.unwrap_err(), expected);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn any_other_failure_keeps_its_reason() {
    let bus = PrivateBus::start();
    let (_server, _calls) = serve(&bus, Answer::Broken).await;
    let mut machine = DbusMachine::over(bus.connect().await);

    let note = machine.processes(false).await.unwrap_err();

    assert!(
        matches!(&note, ScopeNote::Failed(m) if m.contains("netlink down")),
        "{note:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bus_without_the_service_means_sysdeckd_is_not_there() {
    let bus = PrivateBus::start(); // nobody owns org.sysdeck.Daemon1
    let mut machine = DbusMachine::over(bus.connect().await);

    assert_eq!(
        machine.processes(false).await.unwrap_err(),
        ScopeNote::Unavailable
    );
}
