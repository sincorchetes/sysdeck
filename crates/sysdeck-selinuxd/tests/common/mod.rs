//! What the tests of the service share: a private bus, the service on it, and a folder like selinuxfs.

#![allow(dead_code)]

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, Authorizer, Details, testing::Scripted};
use sysdeck_core::wire::{SELINUX_NAME, SELINUX_PATH};
use sysdeck_selinuxd::{enforcer::Kernel, service::SelinuxService};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

#[derive(Clone, Default)]
pub struct Lines(pub Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

/// Says yes, and changes the mode while the user "types the password".
pub struct ChangesWhileAsking(pub PathBuf, pub &'static str);

impl Authorizer for ChangesWhileAsking {
    async fn check(&self, _: &str, _: &str, _: bool) -> Result<(), AuthError> {
        fs::write(&self.0, self.1).unwrap();
        Ok(())
    }
}

pub struct Rig {
    pub _bus: PrivateBus,
    pub _server: Connection,
    pub client: Connection,
    pub dir: PathBuf,
    pub lines: Lines,
    /// What a scripted authorizer was told each question was about.
    pub told: Arc<Mutex<Vec<Details>>>,
}

pub async fn rig_with<A>(name: &str, start: &str, authorizer: impl FnOnce(&PathBuf) -> A) -> Rig
where
    A: Authorizer + Send + Sync + 'static,
{
    let dir = std::env::temp_dir().join(format!("sysdeck-selinux-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("booleans")).unwrap();
    fs::write(dir.join("commit_pending_bools"), "").unwrap();
    fs::write(dir.join("booleans/httpd_can_network_connect"), "0 0\n").unwrap();
    fs::write(dir.join("booleans/other_one"), "0 0\n").unwrap();
    fs::write(dir.join("enforce"), start).unwrap();
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let service = SelinuxService::new(Kernel::at(&dir), authorizer(&dir), lines.clone());
    let server = bus
        .builder()
        .name(SELINUX_NAME)
        .serve_at(SELINUX_PATH, service)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
        _bus: bus,
        _server: server,
        client,
        dir,
        lines,
        told: Arc::default(),
    }
}

pub async fn rig(name: &str, start: &str, answer: Result<(), AuthError>) -> Rig {
    let authorizer = Scripted::new(answer);
    let told = authorizer.told.clone();
    let rig = rig_with(name, start, |_| authorizer).await;
    Rig { told, ..rig }
}

pub fn mode(rig: &Rig) -> String {
    fs::read_to_string(rig.dir.join("enforce"))
        .unwrap()
        .trim()
        .to_owned()
}
