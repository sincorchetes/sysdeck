//! What the tests of the job, the panel and the drawing share: updates, a PackageKit that is said
//! and not run, and the keys.

use std::sync::Mutex;

use crossterm::event::KeyCode;
use futures_util::future::BoxFuture;
use sysdeck_packagekit::{
    Collected, Daemon, Error, Event, Exit, Info, Offline, Options, Package, PackageId, Progress,
    Restart, Status, UpdateDetail,
};
use sysdeck_panel::{Focus, PanelView};

use crate::{
    job::{Message, Request},
    model::Update,
    panel::UpdatesPanel,
    source::Source,
};

pub fn id(name: &str) -> PackageId {
    PackageId::parse(&format!("{name};1.0;x86_64;repo")).unwrap()
}

pub fn package(info: Info, name: &str) -> Package {
    Package {
        info,
        id: id(name),
        summary: format!("The {name} package"),
    }
}

pub fn update(info: Info, name: &str) -> Update {
    Update {
        package: package(info, name),
        detail: None,
    }
}

/// An update with what PackageKit says about it.
pub fn explained(info: Info, name: &str, restart: Restart, cves: &[&str]) -> Update {
    Update {
        package: package(info, name),
        detail: Some(UpdateDetail {
            id: Some(id(name)),
            text: format!("Fixes things in {name}.\nSecond line."),
            changelog: "1.0: first".into(),
            restart,
            issued: "2026-01-02T03:04:05".into(),
            updated: String::new(),
            cves: cves.iter().map(|c| (*c).to_owned()).collect(),
            bugs: vec!["http://bugs/1".into()],
        }),
    }
}

pub fn daemon(distro: &str) -> Daemon {
    Daemon {
        backend: "dummy".into(),
        distro: distro.into(),
        version: "1.4.0".into(),
        locked: false,
        network: 2,
        roles: u64::MAX,
    }
}

pub fn finished(exit: Exit, error: Option<&str>) -> Collected {
    Collected {
        packages: vec![],
        details: vec![],
        updates: vec![],
        repos: vec![],
        restart: Restart::None,
        error: error.map(|words| (1, words.to_owned())),
        exit,
    }
}

/// A PackageKit that answers what it is told to, and writes down what it is asked.
pub struct Fake {
    pub daemon: Mutex<Result<Daemon, Error>>,
    pub updates: Mutex<Result<Vec<Update>, Error>>,
    pub plan: Mutex<Result<Vec<Package>, Error>>,
    pub change: Mutex<Result<Collected, Error>>,
    /// A change that waits to be cancelled instead of finishing.
    pub slow: bool,
    pub calls: Mutex<Vec<String>>,
}

impl Fake {
    pub fn new(updates: Vec<Update>) -> Self {
        Self {
            daemon: Mutex::new(Ok(daemon("fedora;40;x86_64"))),
            updates: Mutex::new(Ok(updates)),
            plan: Mutex::new(Ok(vec![])),
            change: Mutex::new(Ok(finished(Exit::Success, None))),
            slow: false,
            calls: Mutex::new(vec![]),
        }
    }

    fn note(&self, what: String) {
        self.calls.lock().unwrap().push(what);
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

fn names(ids: &[PackageId]) -> String {
    ids.iter()
        .map(PackageId::name)
        .collect::<Vec<_>>()
        .join(",")
}

impl Source for Fake {
    fn daemon(&self) -> BoxFuture<'_, Result<Daemon, Error>> {
        self.note("daemon".into());
        let answer = self.daemon.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn updates(&self) -> BoxFuture<'_, Result<Vec<Update>, Error>> {
        self.note("updates".into());
        let answer = self.updates.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn detail(&self, id: PackageId) -> BoxFuture<'_, Result<Option<UpdateDetail>, Error>> {
        self.note(format!("detail {}", id.name()));
        let detail = explained(Info::Normal, id.name(), Restart::None, &[]).detail;
        Box::pin(async move { Ok(detail) })
    }

    fn plan(&self, ids: Vec<PackageId>) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        self.note(format!("plan {}", names(&ids)));
        let answer = self.plan.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn apply(
        &self,
        ids: Vec<PackageId>,
        options: Options,
    ) -> BoxFuture<'_, Result<Collected, Error>> {
        self.note(format!(
            "apply {} interactive={}",
            names(&ids),
            options.interactive
        ));
        let answer = self.change.lock().unwrap().clone();
        let slow = self.slow;
        Box::pin(async move {
            if let Some(events) = &options.events {
                let _ = events.send(Event::Progress(Progress {
                    status: Status::Downloading,
                    percent: Some(30),
                }));
            }
            if slow && let Some(cancel) = &options.cancel {
                cancel.notified().await;
                return Ok(finished(Exit::Cancelled, None));
            }
            answer
        })
    }

    fn offline(&self) -> BoxFuture<'_, Result<Offline, Error>> {
        Box::pin(async { Ok(Offline::default()) })
    }

    fn download(
        &self,
        ids: Vec<PackageId>,
        options: Options,
    ) -> BoxFuture<'_, Result<Collected, Error>> {
        self.note(format!(
            "download {} interactive={}",
            names(&ids),
            options.interactive
        ));
        let answer = self.change.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn unschedule(&self) -> BoxFuture<'_, Result<(), Error>> {
        self.note("unschedule".into());
        Box::pin(async { Ok(()) })
    }

    fn refresh(&self, options: Options) -> BoxFuture<'_, Result<Collected, Error>> {
        self.note(format!("refresh interactive={}", options.interactive));
        let answer = self.change.lock().unwrap().clone();
        Box::pin(async move { answer })
    }
}

pub fn press(panel: &mut UpdatesPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

/// What the panel asked of the job since the last time.
pub fn sent(panel: &mut UpdatesPanel) -> Vec<Request> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

/// A panel that has been told what PackageKit is and which updates it has, as the job would.
pub fn ready(distro: &str, updates: Vec<Update>) -> UpdatesPanel {
    let mut panel = UpdatesPanel::with(std::sync::Arc::new(Fake::new(vec![])));
    panel.apply(Box::new(Message::Daemon(Ok(daemon(distro)))));
    panel.apply(Box::new(Message::Updates(Ok(updates))));
    let _ = sent(&mut panel);
    panel
}

/// Three updates: a security one with a restart, a bugfix, and a normal one.
pub fn three() -> Vec<Update> {
    vec![
        update(Info::Normal, "powertop"),
        explained(Info::Security, "kernel", Restart::System, &["CVE-2026-1"]),
        update(Info::Bugfix, "gtkhtml2"),
    ]
}
