//! Integration test: the process job against a fake `ProcessSource` (the user's own
//! processes) and a fake `Machine` (every process, from `sysdeckd`).

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use sysdeck_core::host::process::{ProcessSnapshot, ProcessSource, ProcessUsage, RawProcess};
use sysdeck_panel::{Outbox, Update};
use sysdeck_tasks::{
    Command, ID, Message, Scope, ScopeNote, ScopeReport,
    job::{Machine, watch_processes},
};
use tokio::{sync::mpsc, time::timeout};

const WAIT: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_millis(10);

/// Process 1 named `name`, burning `used` ticks of every `total` the machine gets per
/// reading, `n` readings in.
fn snapshot(name: &str, n: u64, used: u64, total: u64) -> ProcessSnapshot {
    ProcessSnapshot {
        processes: vec![RawProcess {
            pid: 1,
            name: name.into(),
            cpu_ticks: used * n,
            ..RawProcess::default()
        }],
        machine_ticks: total * n,
        cores: 1,
    }
}

/// The user's own processes: one core, 40 ticks of every 100 for process 1.
struct Ticking(AtomicU64);

impl ProcessSource for Ticking {
    fn snapshot(&self) -> Result<ProcessSnapshot, String> {
        Ok(snapshot(
            "own",
            self.0.fetch_add(1, Ordering::SeqCst),
            40,
            100,
        ))
    }
}

struct Broken;

impl ProcessSource for Broken {
    fn snapshot(&self) -> Result<ProcessSnapshot, String> {
        Err("no proc".into())
    }
}

fn own() -> Ticking {
    Ticking(AtomicU64::new(1))
}

type Calls = Arc<Mutex<Vec<bool>>>;

/// The whole machine: first the scripted answers, then good readings (or none).
struct Remote {
    script: VecDeque<Result<ProcessSnapshot, ScopeNote>>,
    then_ok: bool,
    n: u64,
    /// The `interactive` flag of every call.
    calls: Calls,
}

impl Machine for Remote {
    async fn processes(&mut self, interactive: bool) -> Result<ProcessSnapshot, ScopeNote> {
        self.calls.lock().unwrap().push(interactive);
        if let Some(reply) = self.script.pop_front() {
            return reply;
        }
        self.n += 1;
        if self.then_ok {
            Ok(snapshot("machine", self.n, 10, 100))
        } else {
            Err(ScopeNote::Unavailable)
        }
    }
}

fn remote(script: Vec<Result<ProcessSnapshot, ScopeNote>>, then_ok: bool) -> (Remote, Calls) {
    let calls = Calls::default();
    let machine = Remote {
        script: script.into(),
        then_ok,
        n: 0,
        calls: calls.clone(),
    };
    (machine, calls)
}

#[derive(Debug)]
enum Event {
    Processes(Result<Vec<ProcessUsage>, String>),
    Scope(ScopeReport),
}

async fn next(rx: &mut mpsc::Receiver<Update>) -> Event {
    let update = timeout(WAIT, rx.recv()).await.expect("timed out").unwrap();
    assert_eq!(update.panel, ID);
    match *update
        .message
        .downcast::<Message>()
        .expect("a tasks message")
    {
        Message::Processes(result) => Event::Processes(result),
        Message::Scope(report) => Event::Scope(report),
        _ => panic!("the process job sent something else"),
    }
}

/// The next list, which must not be preceded by a change of scope.
async fn next_list(rx: &mut mpsc::Receiver<Update>) -> Result<Vec<ProcessUsage>, String> {
    match next(rx).await {
        Event::Processes(result) => result,
        other => panic!("expected a list, got {other:?}"),
    }
}

/// Skips the lists until the job announces a scope. The job sends a list every few
/// milliseconds, so a scope that never comes is told apart by a count, quickly.
async fn next_scope(rx: &mut mpsc::Receiver<Update>) -> ScopeReport {
    for _ in 0..100 {
        if let Event::Scope(report) = next(rx).await {
            return report;
        }
    }
    panic!("the job never announced a scope");
}

struct Job {
    rx: mpsc::Receiver<Update>,
    commands: mpsc::Sender<Command>,
    task: tokio::task::JoinHandle<()>,
}

fn start(own: impl ProcessSource + Sync + 'static, machine: impl Machine + 'static) -> Job {
    let (tx, rx) = mpsc::channel(64);
    let (commands, receiver) = mpsc::channel(4);
    let task = tokio::spawn(watch_processes(
        own,
        machine,
        receiver,
        Outbox::new(ID, tx),
        EVERY,
    ));
    Job { rx, commands, task }
}

#[tokio::test]
async fn the_first_reading_has_no_percentage_and_the_next_one_does() {
    let (machine, _calls) = remote(vec![], false);
    let mut job = start(own(), machine);

    assert_eq!(next_list(&mut job.rx).await.unwrap()[0].cpu_percent, None);
    assert_eq!(
        next_list(&mut job.rx).await.unwrap()[0].cpu_percent,
        Some(40.0)
    );
}

#[tokio::test]
async fn a_failed_reading_is_reported_and_reading_goes_on() {
    let (machine, _calls) = remote(vec![], false);
    let mut job = start(Broken, machine);

    assert_eq!(next_list(&mut job.rx).await.unwrap_err(), "no proc");
    assert_eq!(next_list(&mut job.rx).await.unwrap_err(), "no proc");
}

#[tokio::test]
async fn the_job_stops_when_the_ui_is_gone() {
    let (machine, _calls) = remote(vec![], false);
    let mut job = start(Broken, machine);

    next_list(&mut job.rx).await.unwrap_err();
    drop(job.rx);
    timeout(WAIT, job.task)
        .await
        .expect("the job did not stop")
        .unwrap();
}

#[tokio::test]
async fn nobody_is_asked_for_the_machine_unless_the_panel_says_so() {
    let (machine, calls) = remote(vec![], true);
    let mut job = start(own(), machine);

    for _ in 0..3 {
        assert_eq!(next_list(&mut job.rx).await.unwrap()[0].process.name, "own");
    }
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn showing_all_announces_it_then_reads_the_machine_asking_once_with_interaction() {
    let (machine, calls) = remote(vec![], true);
    let mut job = start(own(), machine);
    job.commands.send(Command::ShowAll).await.unwrap();

    let report = next_scope(&mut job.rx).await;
    assert_eq!(
        report,
        ScopeReport {
            scope: Scope::All,
            note: None
        }
    );
    // What follows the announcement is the machine's, with nothing from the user's.
    let first = next_list(&mut job.rx).await.unwrap();
    assert_eq!(first[0].process.name, "machine");
    assert_eq!(first[0].cpu_percent, None, "a new source starts afresh");
    let second = next_list(&mut job.rx).await.unwrap();
    assert_eq!(second[0].cpu_percent, Some(10.0));
    // Only the reading the key asked for may open a password prompt, never a poll.
    assert_eq!(*calls.lock().unwrap(), [true, false]);
}

#[tokio::test]
async fn when_the_machine_cannot_be_read_the_job_falls_back_and_says_why() {
    let refusal = Err(ScopeNote::AuthenticationRequired);
    let (machine, calls) = remote(vec![refusal], true);
    let mut job = start(own(), machine);
    job.commands.send(Command::ShowAll).await.unwrap();

    let report = next_scope(&mut job.rx).await;
    assert_eq!(report.scope, Scope::Own);
    assert_eq!(report.note, Some(ScopeNote::AuthenticationRequired));
    assert_eq!(next_list(&mut job.rx).await.unwrap()[0].process.name, "own");
    assert_eq!(*calls.lock().unwrap(), [true]);
    // And it stays on the user's processes: the machine is not asked again.
    next_list(&mut job.rx).await.unwrap();
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_authorization_that_lapses_sends_the_job_back_to_the_user() {
    let script = vec![Ok(snapshot("machine", 1, 10, 100))];
    let (machine, calls) = remote(script, false);
    let mut job = start(own(), machine);
    job.commands.send(Command::ShowAll).await.unwrap();

    assert_eq!(next_scope(&mut job.rx).await.scope, Scope::All);
    assert_eq!(
        next_list(&mut job.rx).await.unwrap()[0].process.name,
        "machine"
    );
    let back = next_scope(&mut job.rx).await;
    assert_eq!(back.scope, Scope::Own);
    assert_eq!(back.note, Some(ScopeNote::Unavailable));
    assert_eq!(next_list(&mut job.rx).await.unwrap()[0].process.name, "own");
    assert_eq!(*calls.lock().unwrap(), [true, false]);
}

#[tokio::test]
async fn showing_only_the_users_own_goes_back_without_a_note() {
    let (machine, _calls) = remote(vec![], true);
    let mut job = start(own(), machine);
    job.commands.send(Command::ShowAll).await.unwrap();
    assert_eq!(next_scope(&mut job.rx).await.scope, Scope::All);

    job.commands.send(Command::ShowOwn).await.unwrap();

    let report = next_scope(&mut job.rx).await;
    assert_eq!(
        report,
        ScopeReport {
            scope: Scope::Own,
            note: None
        }
    );
    assert_eq!(next_list(&mut job.rx).await.unwrap()[0].process.name, "own");
}

#[tokio::test]
async fn a_panel_that_drops_its_commands_does_not_stop_the_readings() {
    let (machine, _calls) = remote(vec![], true);
    let mut job = start(own(), machine);
    drop(job.commands);

    for _ in 0..3 {
        assert_eq!(next_list(&mut job.rx).await.unwrap()[0].process.name, "own");
    }
}
