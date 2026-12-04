//! What the tests of the job, the panel and the drawing share: packages, a PackageKit that is
//! said and not run, and the keys.

use std::sync::{Arc, Mutex};

use crossterm::event::KeyCode;
use futures_util::future::BoxFuture;
use sysdeck_packagekit::{
    Change, Collected, Daemon, Details, Error, Exit, Info, Options, Package, PackageId, Repo,
    Restart,
};
use sysdeck_panel::{Focus, PanelView};

use crate::{
    act::Act,
    job::{Message, Request},
    panel::PackagesPanel,
    source::{About, Query, Source},
};

pub fn package(info: Info, name: &str, version: &str) -> Package {
    Package {
        info,
        id: PackageId::parse(&format!("{name};{version};x86_64;repo")).unwrap(),
        summary: format!("The {name} package"),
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

pub fn about() -> About {
    About {
        details: Details {
            summary: "A shell".into(),
            description: "Runs commands.\nSecond line.".into(),
            license: "GPL-3.0".into(),
            url: "https://example.org".into(),
            size: 2048,
        },
        versions: vec![
            package(Info::Installed, "bash", "5.2"),
            package(Info::Available, "bash", "5.1"),
        ],
    }
}

/// A PackageKit that answers the same every time and writes down what it is asked.
#[derive(Default)]
pub struct Fake {
    pub calls: Mutex<Vec<String>>,
}

impl Fake {
    fn note(&self, what: String) {
        self.calls.lock().unwrap().push(what);
    }
}

impl Source for Fake {
    fn daemon(&self) -> BoxFuture<'_, Result<Daemon, Error>> {
        self.note("daemon".into());
        Box::pin(async { Ok(daemon("fedora;40;x86_64")) })
    }

    fn list(&self, query: Query) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        self.note(format!("list {query:?}"));
        Box::pin(async { Ok(vec![package(Info::Installed, "bash", "5.2")]) })
    }

    fn about(&self, id: PackageId) -> BoxFuture<'_, Result<About, Error>> {
        self.note(format!("about {}", id.name()));
        Box::pin(async { Ok(about()) })
    }

    fn section(
        &self,
        id: String,
    ) -> BoxFuture<'_, Result<sysdeck_core::repository::edit::Section, String>> {
        self.note(format!("section {id}"));
        Box::pin(async { Err("no file here".to_owned()) })
    }

    fn key(&self, from: String) -> BoxFuture<'_, Result<sysdeck_core::repository::Key, String>> {
        self.note(format!("key {from}"));
        Box::pin(async { Err("no key here".to_owned()) })
    }

    fn apt(&self) -> BoxFuture<'_, Vec<sysdeck_core::repository::apt::Entry>> {
        self.note("apt".into());
        Box::pin(async { vec![] })
    }

    fn file(&self, path: String) -> BoxFuture<'_, Result<(Option<PackageId>, Details), Error>> {
        self.note(format!("file {path}"));
        Box::pin(async { Ok((None, about().details)) })
    }

    fn repos(&self) -> BoxFuture<'_, Result<Vec<Repo>, Error>> {
        self.note("repos".into());
        Box::pin(async { Ok(repositories()) })
    }

    fn plan(&self, act: Act) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        self.note(format!("plan {}", act.doing()));
        Box::pin(async { Ok(vec![]) })
    }

    fn apply(&self, act: Act, options: Options) -> BoxFuture<'_, Result<Collected, Error>> {
        self.note(format!(
            "apply {} interactive={}",
            act.doing(),
            options.interactive
        ));
        Box::pin(async {
            Ok(Collected {
                packages: vec![],
                details: vec![],
                updates: vec![],
                repos: vec![],
                restart: Restart::None,
                error: None,
                exit: Exit::Success,
            })
        })
    }
}

pub fn press(panel: &mut PackagesPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

/// What the panel asked of the job since the last time.
pub fn sent(panel: &mut PackagesPanel) -> Vec<Request> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

/// A panel that has been told what PackageKit is and what is installed, as the job would.
pub fn ready(distro: &str) -> PackagesPanel {
    let mut panel = PackagesPanel::with(Arc::new(Fake::default()));
    panel.apply(Box::new(Message::Daemon(Ok(daemon(distro)))));
    panel.apply(Box::new(Message::List {
        query: Query::Installed,
        result: Ok(vec![
            package(Info::Installed, "zsh", "5.9"),
            package(Info::Installed, "bash", "5.2"),
        ]),
    }));
    panel
}

/// The first package (`bash`) open, with its two versions.
pub fn opened(distro: &str) -> PackagesPanel {
    let mut panel = ready(distro);
    press(&mut panel, KeyCode::Enter);
    let id = package(Info::Installed, "bash", "5.2").id;
    assert_eq!(sent(&mut panel), [Request::About(id.clone())]);
    panel.apply(Box::new(Message::About {
        id,
        result: Ok(about()),
    }));
    panel
}

pub fn act(change: &Change) -> Act {
    Act::Packages(change.clone())
}

pub fn repositories() -> Vec<Repo> {
    [("updates", true), ("epel", false)]
        .map(|(id, enabled)| Repo::parse(id, "A repository", enabled).unwrap())
        .to_vec()
}

/// A panel looking at the two repositories.
pub fn in_repos(distro: &str) -> PackagesPanel {
    let mut panel = ready(distro);
    press(&mut panel, KeyCode::Char('R'));
    assert_eq!(sent(&mut panel), [Request::Repos]);
    panel.apply(Box::new(Message::Repos(Ok(repositories()))));
    panel
}
