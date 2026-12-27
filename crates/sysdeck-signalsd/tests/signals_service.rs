//! Integration test: `sysdeck-core`'s client against `SignalsService` on a private bus,
//! with a scripted authorizer, a fake signaller and a journal the test reads back.

use std::{
    fs,
    os::unix::process::ExitStatusExt,
    process::{Child, Command},
    sync::{Arc, Mutex},
    thread::sleep,
    time::{Duration, Instant},
};

use sysdeck_audit::Journal;
use sysdeck_authz::{
    AuthError, PolkitAuthorizer,
    testing::{AllowAll, Scripted},
};
use sysdeck_core::{
    daemon::send_signal,
    host::{
        process::parse,
        signal::{Signal, SignalError},
    },
    wire::{ACTION_PROCESSES_SIGNAL, SIGNALS_NAME, SIGNALS_PATH},
};
use sysdeck_signalsd::{
    service::SignalsService,
    signaller::{Kernel, Signaller},
};
use sysdeck_testutil::{PrivateBus, serve_polkit};
use zbus::{Connection, fdo};

/// The pid the service believes is its own.
const OWN_PID: u32 = 4242;

type Calls = Arc<Mutex<Vec<(u32, u64, Signal)>>>;
type Lines = Arc<Mutex<Vec<String>>>;

/// A signaller that signals nothing: it records what it is asked and answers `result`.
struct Fake {
    result: Result<(), SignalError>,
    calls: Calls,
}

impl Signaller for Fake {
    fn send(&self, pid: u32, start_ticks: u64, signal: Signal) -> Result<(), SignalError> {
        self.calls.lock().unwrap().push((pid, start_ticks, signal));
        self.result.clone()
    }
}

/// A journal the test can read.
struct Notes(Lines);

impl Journal for Notes {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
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
    async fn start<A>(authorizer: A, result: Result<(), SignalError>) -> Self
    where
        A: sysdeck_authz::Authorizer + Send + Sync + 'static,
    {
        let calls = Calls::default();
        let signaller = Fake {
            result,
            calls: calls.clone(),
        };
        let bus = PrivateBus::start();
        let (server, lines) = serve(&bus, signaller, authorizer).await;
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            calls,
            lines,
        }
    }

    async fn send(&self, pid: u32, signal: Signal, interactive: bool) -> zbus::Result<()> {
        send_signal(&self.client, pid, 777, signal, interactive).await
    }
}

async fn serve<S, A>(bus: &PrivateBus, signaller: S, authorizer: A) -> (Connection, Lines)
where
    S: Signaller + Send + Sync + 'static,
    A: sysdeck_authz::Authorizer + Send + Sync + 'static,
{
    let lines = Lines::default();
    let service = SignalsService::new(signaller, authorizer, Notes(lines.clone()), OWN_PID);
    let server = bus
        .builder()
        .name(SIGNALS_NAME)
        .serve_at(SIGNALS_PATH, service)
        .build()
        .await
        .unwrap();
    (server, lines)
}

fn fdo_error(error: zbus::Error) -> fdo::Error {
    match error {
        zbus::Error::FDO(e) => *e,
        other => panic!("not a D-Bus error: {other:?}"),
    }
}

/// The real user id of this test, which is who the service sees as the caller.
fn own_uid() -> u32 {
    parse::uid(&fs::read_to_string("/proc/self/status").unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_request_reaches_the_signaller_and_is_written_down() {
    let rig = Rig::start(AllowAll, Ok(())).await;

    rig.send(31337, Signal::Hup, false).await.unwrap();

    assert_eq!(*rig.calls.lock().unwrap(), [(31337, 777, Signal::Hup)]);
    let lines = rig.lines.lock().unwrap().clone();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let want = format!("uid {} asked \"SIGHUP\" for pid 31337 (?): done", own_uid());
    assert_eq!(lines[0], want);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_caller_the_action_and_the_interactive_flag_reach_the_authorizer() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start(authorizer, Ok(())).await;

    rig.send(31337, Signal::Term, false).await.unwrap();
    rig.send(31337, Signal::Term, true).await.unwrap();

    // The question says which signal and which process, and those are the words that the
    // message of the action has: polkit shows a `$(key)` it is not given as it is written.
    let told = told.lock().unwrap();
    let said: Vec<(&str, &str)> = told[0].pairs().collect();
    assert_eq!(said, [("signal", "SIGTERM"), ("pid", "31337")]);
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    assert_eq!(
        sysdeck_testutil::message_keys(policy, ACTION_PROCESSES_SIGNAL),
        ["pid", "signal"]
    );

    let caller = rig.client.unique_name().unwrap().to_string();
    let action = ACTION_PROCESSES_SIGNAL.to_owned();
    assert_eq!(
        *asked.lock().unwrap(),
        [
            (caller.clone(), action.clone(), false),
            (caller, action, true)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_reaches_the_client_as_its_dbus_error_and_nothing_is_signalled() {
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

        let error = fdo_error(rig.send(31337, Signal::Kill, false).await.unwrap_err());

        let got = match error {
            fdo::Error::AccessDenied(_) => "AccessDenied",
            fdo::Error::InteractiveAuthorizationRequired(_) => "InteractiveAuthorizationRequired",
            fdo::Error::Failed(_) => "Failed",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(got, expected);
        assert!(
            rig.calls.lock().unwrap().is_empty(),
            "{expected}: it signalled"
        );
        let lines = rig.lines.lock().unwrap().clone();
        assert!(lines[0].contains("refused"), "{lines:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_service_never_signals_itself_and_does_not_even_ask_for_a_password() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Ok(())).await;

    let error = fdo_error(rig.send(OWN_PID, Signal::Kill, true).await.unwrap_err());

    assert!(matches!(error, fdo::Error::InvalidArgs(_)), "{error:?}");
    assert!(asked.lock().unwrap().is_empty());
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signal_that_is_not_on_the_list_is_refused_before_anything_else() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Ok(())).await;

    let reply = rig
        .client
        .call_method(
            Some(SIGNALS_NAME),
            SIGNALS_PATH,
            Some(SIGNALS_NAME),
            "Send",
            &(31337_u32, 777_u64, "SIGSEGV", true),
        )
        .await;

    let error = fdo_error(reply.unwrap_err());
    assert!(matches!(error, fdo::Error::InvalidArgs(_)), "{error:?}");
    assert!(asked.lock().unwrap().is_empty());
    assert!(rig.calls.lock().unwrap().is_empty());
    let lines = rig.lines.lock().unwrap().clone();
    assert!(
        lines[0].contains("\"SIGSEGV\"") && lines[0].contains("refused"),
        "{lines:?}"
    );

    // A name of any length is written down, and answered, no longer than a name is.
    let long = "SIGTERM\n".repeat(100_000);
    let reply = rig
        .client
        .call_method(
            Some(SIGNALS_NAME),
            SIGNALS_PATH,
            Some(SIGNALS_NAME),
            "Send",
            &(31337_u32, 777_u64, long.as_str(), true),
        )
        .await;
    let fdo::Error::InvalidArgs(said) = fdo_error(reply.unwrap_err()) else {
        panic!("not an invalid argument");
    };
    assert!(said.starts_with("\"SIGTERM?SIGTERM?\" is not"), "{said}");
    let lines = rig.lines.lock().unwrap().clone();
    assert!(lines[1].contains("\"SIGTERM?SIGTERM?\""), "{lines:?}");
    assert!(lines[1].len() < 200, "{}", lines[1].len());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_goes_wrong_when_signalling_reaches_the_client_as_its_dbus_error() {
    let cases = [
        (SignalError::Gone, "UnixProcessIdUnknown"),
        (SignalError::Protected, "InvalidArgs"),
        (SignalError::NotPermitted, "Failed"),
        (SignalError::Failed("boom".into()), "Failed"),
    ];
    for (failure, expected) in cases {
        let rig = Rig::start(AllowAll, Err(failure)).await;

        let error = fdo_error(rig.send(31337, Signal::Term, false).await.unwrap_err());

        let got = match error {
            fdo::Error::UnixProcessIdUnknown(_) => "UnixProcessIdUnknown",
            fdo::Error::InvalidArgs(_) => "InvalidArgs",
            fdo::Error::Failed(_) => "Failed",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(got, expected);
        let lines = rig.lines.lock().unwrap().clone();
        assert!(lines[0].contains("refused"), "{lines:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn polkit_is_asked_about_signalling_with_the_flag_of_the_call() {
    let bus = PrivateBus::start();
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let signaller = Fake {
        result: Ok(()),
        calls: Calls::default(),
    };
    let authorizer = PolkitAuthorizer::new(bus.connect().await);
    let (_server, _lines) = serve(&bus, signaller, authorizer).await;
    let client = bus.connect().await;

    send_signal(&client, 31337, 777, Signal::Term, false)
        .await
        .unwrap();
    send_signal(&client, 31337, 777, Signal::Term, true)
        .await
        .unwrap();

    let seen: Vec<(String, u32)> = asked
        .lock()
        .unwrap()
        .iter()
        .map(|a| (a.action.clone(), a.flags))
        .collect();
    let action = ACTION_PROCESSES_SIGNAL.to_owned();
    assert_eq!(
        seen,
        [(action.clone(), 0), (action, 1)],
        "1 is AllowUserInteraction"
    );
}

/// A process that does nothing for a while; killed when the test ends.
struct Sleeper(Child);

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn through_the_kernel_the_signal_ends_the_process_and_the_journal_names_it() {
    let sleeper = Sleeper(Command::new("sleep").arg("30").spawn().unwrap());
    let pid = sleeper.0.id();
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let start_ticks = parse::stat(&stat).unwrap().start_ticks;
    let bus = PrivateBus::start();
    let (_server, lines) = serve(&bus, Kernel, AllowAll).await;
    let client = bus.connect().await;

    send_signal(&client, pid, start_ticks, Signal::Term, false)
        .await
        .unwrap();

    let mut sleeper = sleeper;
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = sleeper.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the process did not end");
        sleep(Duration::from_millis(10));
    };
    assert_eq!(status.signal(), Some(15));
    let lines = lines.lock().unwrap().clone();
    let want = format!(
        "uid {} asked \"SIGTERM\" for pid {pid} (sleep): done",
        own_uid()
    );
    assert_eq!(lines, [want]);
}

#[tokio::test(flavor = "multi_thread")]
async fn through_the_kernel_a_process_that_changed_is_left_alone() {
    let mut sleeper = Sleeper(Command::new("sleep").arg("30").spawn().unwrap());
    let pid = sleeper.0.id();
    let bus = PrivateBus::start();
    let (_server, _lines) = serve(&bus, Kernel, AllowAll).await;
    let client = bus.connect().await;

    let error = send_signal(&client, pid, 1, Signal::Kill, false)
        .await
        .unwrap_err();

    assert!(matches!(
        fdo_error(error),
        fdo::Error::UnixProcessIdUnknown(_)
    ));
    assert!(
        sleeper.0.try_wait().unwrap().is_none(),
        "it must still be alive"
    );
}
