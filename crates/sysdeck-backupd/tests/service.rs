//! The service on a private bus, with polkit scripted and a machine of its own behind it.

use std::future::Future;
use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, testing::Scripted};
use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{Beginning, CycleRequest, Refusal};
use sysdeck_backupd::{
    runs::{Runs, Unreachable},
    service::BackupsService,
};
use sysdeck_core::backups::{ACTION_BACKUPS_READ, ACTION_BACKUPS_RUN, BACKUPS_NAME, BACKUPS_PATH};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

#[derive(Clone)]
struct Machine {
    volumes: Result<Vec<String>, Unreachable>,
    began: Result<Beginning, Unreachable>,
    sweep: Result<String, Unreachable>,
    runs: Vec<String>,
    calendar: Vec<String>,
    started: Arc<Mutex<Vec<CycleRequest>>>,
    list_reads: Arc<Mutex<u32>>,
}

impl Machine {
    fn new() -> Self {
        Self {
            volumes: Ok(vec!["vg0/data".into(), "vg0/home".into()]),
            began: Ok(Beginning::Began(RunId::new(0xab))),
            sweep: Ok("removed=1 unmounted=1 kept=0 failed=0 lookalikes=0 journals=1".into()),
            runs: vec!["run 00000000000000ab alive".into()],
            calendar: vec![
                "calendar vg0/data state=new late=no ok=- failed=- last=- next=now".into(),
            ],
            started: Arc::default(),
            list_reads: Arc::default(),
        }
    }
}

impl Runs for Machine {
    fn volumes(&self) -> impl Future<Output = Result<Vec<String>, Unreachable>> + Send {
        *self.list_reads.lock().unwrap() += 1;
        std::future::ready(self.volumes.clone())
    }
    fn start(
        &self,
        request: &CycleRequest,
    ) -> impl Future<Output = Result<Beginning, Unreachable>> + Send {
        self.started.lock().unwrap().push(request.clone());
        std::future::ready(self.began)
    }
    fn sweep(&self) -> impl Future<Output = Result<String, Unreachable>> + Send {
        std::future::ready(self.sweep.clone())
    }
    fn calendar(&self) -> impl Future<Output = Vec<String>> + Send {
        std::future::ready(self.calendar.clone())
    }
    fn runs(&self) -> impl Future<Output = Vec<String>> + Send {
        std::future::ready(self.runs.clone())
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    machine: Machine,
    questions: Arc<Mutex<Vec<(String, String, bool)>>>,
    lines: Lines,
}

async fn rig(machine: Machine, answer: Result<(), AuthError>) -> Rig {
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let polkit = Scripted::new(answer);
    let questions = polkit.asked.clone();
    let service = BackupsService::new(machine.clone(), polkit, lines.clone());
    let server = bus
        .builder()
        .name(BACKUPS_NAME)
        .serve_at(BACKUPS_PATH, service)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
        _bus: bus,
        _server: server,
        client,
        machine,
        questions,
        lines,
    }
}

async fn call(rig: &Rig, method: &str, interactive: bool) -> zbus::Result<zbus::Message> {
    let body = (interactive,);
    rig.client
        .call_method(
            Some(BACKUPS_NAME),
            BACKUPS_PATH,
            Some("org.sysdeck.Backups1"),
            method,
            &body,
        )
        .await
}

async fn run_now(rig: &Rig, volume: &str, interactive: bool) -> Result<String, String> {
    let body = (volume, interactive);
    let called = rig
        .client
        .call_method(
            Some(BACKUPS_NAME),
            BACKUPS_PATH,
            Some("org.sysdeck.Backups1"),
            "RunNow",
            &body,
        )
        .await;
    match called {
        Ok(reply) => Ok(reply.body().deserialize::<String>().unwrap()),
        Err(error) => Err(error.to_string()),
    }
}

fn asked(rig: &Rig) -> Vec<(String, bool)> {
    rig.questions
        .lock()
        .unwrap()
        .iter()
        .map(|(_, action, interactive)| (action.clone(), *interactive))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_volume_on_the_list_that_polkit_allows_starts_a_run_and_is_noted() {
    let rig = rig(Machine::new(), Ok(())).await;
    assert_eq!(
        run_now(&rig, "vg0/data", false).await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(
        run_now(&rig, "vg0/home", true).await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(
        asked(&rig),
        [
            (ACTION_BACKUPS_RUN.to_owned(), false),
            (ACTION_BACKUPS_RUN.to_owned(), true)
        ]
    );
    let started: Vec<String> = rig
        .machine
        .started
        .lock()
        .unwrap()
        .iter()
        .map(|r| r.encode())
        .collect();
    assert_eq!(
        started,
        ["cycle vg=vg0 lv=data\n", "cycle vg=vg0 lv=home\n"]
    );
    let lines = rig.lines.0.lock().unwrap();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("backups run vg0/data"), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_never_reaches_the_list_or_the_run_and_is_noted() {
    let rig = rig(Machine::new(), Err(AuthError::NotAuthorized)).await;
    assert!(run_now(&rig, "vg0/data", true).await.is_err());
    assert!(call(&rig, "Sweep", true).await.is_err());
    assert!(call(&rig, "Status", true).await.is_err());
    assert!(rig.machine.started.lock().unwrap().is_empty());
    assert_eq!(
        *rig.machine.list_reads.lock().unwrap(),
        0,
        "the list is not read for someone who may not ask"
    );
    let lines = rig.lines.0.lock().unwrap();
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| l.contains("refused")), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_a_volume_is_refused_before_polkit_is_asked() {
    let rig = rig(Machine::new(), Ok(())).await;
    for bad in [
        "",
        "vg0",
        "vg0/",
        "/data",
        "vg0/a/b",
        "../x",
        "vg0/..",
        "vg0/data;rm",
        "-vg/data",
        "vg0/da ta",
        "vg0/data\n",
        "vg0 /data",
    ] {
        assert!(run_now(&rig, bad, false).await.is_err(), "{bad:?}");
    }
    assert!(rig.questions.lock().unwrap().is_empty());
    assert!(rig.machine.started.lock().unwrap().is_empty());
    assert_eq!(rig.lines.0.lock().unwrap().len(), 12, "each is noted");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_volume_that_is_not_on_the_list_is_refused_after_polkit_and_no_run_is_asked() {
    let rig = rig(Machine::new(), Ok(())).await;
    let error = run_now(&rig, "vg0/secrets", false).await.unwrap_err();
    assert!(error.contains("not on the list"), "{error}");
    assert_eq!(asked(&rig).len(), 1, "polkit came first");
    assert!(rig.machine.started.lock().unwrap().is_empty());
    let mut broken = Machine::new();
    broken.volumes = Err(Unreachable);
    let rig = self::rig(broken, Ok(())).await;
    assert!(
        run_now(&rig, "vg0/data", false)
            .await
            .unwrap_err()
            .contains("cannot be read")
    );
    assert!(rig.machine.started.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_does_not_begin_says_why_in_words_and_not_what_the_run_said() {
    for (began, word) in [
        (Ok(Beginning::Not(Refusal::Refused)), "refused it"),
        (Ok(Beginning::Not(Refusal::Busy)), "is busy"),
        (Ok(Beginning::Not(Refusal::Failed)), "did not begin"),
        (Err(Unreachable), "did not begin"),
    ] {
        let mut machine = Machine::new();
        machine.began = began;
        let rig = rig(machine, Ok(())).await;
        let error = run_now(&rig, "vg0/data", false).await.unwrap_err();
        assert!(error.contains(word), "{error}");
        assert!(!error.contains("started"), "{error}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_status_is_the_volumes_and_the_runs_for_who_may_read() {
    let rig = rig(Machine::new(), Ok(())).await;
    let reply = call(&rig, "Status", false).await.unwrap();
    let lines: Vec<String> = reply.body().deserialize().unwrap();
    assert_eq!(
        lines,
        [
            "volume vg0/data",
            "volume vg0/home",
            "calendar vg0/data state=new late=no ok=- failed=- last=- next=now",
            "run 00000000000000ab alive"
        ]
    );
    assert_eq!(asked(&rig), [(ACTION_BACKUPS_READ.to_owned(), false)]);
    let mut broken = Machine::new();
    broken.volumes = Err(Unreachable);
    let rig = self::rig(broken, Ok(())).await;
    assert!(call(&rig, "Status", false).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sweep_is_asked_as_a_run_is_and_says_only_counts() {
    let rig = rig(Machine::new(), Ok(())).await;
    let reply = call(&rig, "Sweep", true).await.unwrap();
    assert_eq!(
        reply.body().deserialize::<String>().unwrap(),
        "removed=1 unmounted=1 kept=0 failed=0 lookalikes=0 journals=1"
    );
    assert_eq!(asked(&rig), [(ACTION_BACKUPS_RUN.to_owned(), true)]);
    let mut broken = Machine::new();
    broken.sweep = Err(Unreachable);
    let rig = self::rig(broken, Ok(())).await;
    assert!(call(&rig, "Sweep", false).await.is_err());
}
