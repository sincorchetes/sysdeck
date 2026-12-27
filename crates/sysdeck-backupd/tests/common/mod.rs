//! The service on a private bus, with polkit scripted and a machine of its own behind it.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::future::Future;
use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, Details, testing::Scripted};
use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{Beginning, CycleRequest};
use sysdeck_backupd::{
    runs::{Runs, Unreachable},
    service::BackupsService,
};
use sysdeck_core::backups::summary::Summary;
use sysdeck_core::backups::{BACKUPS_NAME, BACKUPS_PATH};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

#[derive(Clone, Default)]
pub struct Lines(pub Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

#[derive(Clone)]
pub struct Machine {
    pub volumes: Result<Vec<String>, Unreachable>,
    pub began: Result<Beginning, Unreachable>,
    pub sweep: Result<String, Unreachable>,
    pub runs: Vec<String>,
    pub calendar: Vec<String>,
    pub started: Arc<Mutex<Vec<CycleRequest>>>,
    pub list_reads: Arc<Mutex<u32>>,
    pub summary: Summary,
    pub summaries: Arc<Mutex<u32>>,
}

impl Machine {
    pub fn new() -> Self {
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
            summary: Summary::default(),
            summaries: Arc::default(),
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
    fn summary(&self) -> impl Future<Output = Summary> + Send {
        *self.summaries.lock().unwrap() += 1;
        std::future::ready(self.summary)
    }
    fn runs(&self) -> impl Future<Output = Vec<String>> + Send {
        std::future::ready(self.runs.clone())
    }
}

pub struct Rig {
    pub _bus: PrivateBus,
    pub _server: Connection,
    pub client: Connection,
    pub machine: Machine,
    pub questions: Arc<Mutex<Vec<(String, String, bool)>>>,
    pub told: Arc<Mutex<Vec<Details>>>,
    pub lines: Lines,
}

pub async fn rig(machine: Machine, answer: Result<(), AuthError>) -> Rig {
    rig_keeping(machine, answer, None).await
}

/// The same, with the time that a summary is kept chosen (`None` is what the service has).
pub async fn rig_keeping(
    machine: Machine,
    answer: Result<(), AuthError>,
    kept: Option<std::time::Duration>,
) -> Rig {
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let polkit = Scripted::new(answer);
    let questions = polkit.asked.clone();
    let told = polkit.told.clone();
    let mut service = BackupsService::new(machine.clone(), polkit, lines.clone());
    if let Some(kept) = kept {
        service = service.with_summary_kept(kept);
    }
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
        told,
        lines,
    }
}

pub async fn call(rig: &Rig, method: &str, interactive: bool) -> zbus::Result<zbus::Message> {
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

pub async fn run_now(rig: &Rig, volume: &str, interactive: bool) -> Result<String, String> {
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

pub fn asked(rig: &Rig) -> Vec<(String, bool)> {
    rig.questions
        .lock()
        .unwrap()
        .iter()
        .map(|(_, action, interactive)| (action.clone(), *interactive))
        .collect()
}

pub async fn run_source(rig: &Rig, source: &str, interactive: bool) -> Result<String, String> {
    let body = (source, interactive);
    let called = rig
        .client
        .call_method(
            Some(BACKUPS_NAME),
            BACKUPS_PATH,
            Some("org.sysdeck.Backups1"),
            "RunSourceNow",
            &body,
        )
        .await;
    match called {
        Ok(reply) => Ok(reply.body().deserialize::<String>().unwrap()),
        Err(error) => Err(error.to_string()),
    }
}

pub fn encoded(rig: &Rig) -> Vec<String> {
    rig.machine
        .started
        .lock()
        .unwrap()
        .iter()
        .map(|r| r.encode())
        .collect()
}
