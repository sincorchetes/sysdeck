//! `Reload`: the settings are read again, and applied.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::future::BoxFuture;
use sysdeck_core::clipboard_settings::ClipboardSettings;
use sysdeck_owners::{Denied, Everyone};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, Proxy};
use zeroize::Zeroizing;

use super::*;
use crate::{
    history::{Content, History, Limits},
    put::Put,
};

struct Chosen(Mutex<ClipboardSettings>);

impl Settings for Chosen {
    fn current(&self) -> ClipboardSettings {
        self.0.lock().unwrap().clone()
    }
}

struct Nobody;

impl Owners for Nobody {
    fn check(&self, _: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Err(Denied::NotOwner("/home/user/python3".into())) })
    }
}

struct NoPut;

impl Put for NoPut {
    fn put(&self, _: &Content) -> Result<(), String> {
        Ok(())
    }
}

struct Rig {
    history: Shared,
    chosen: Arc<Chosen>,
    quit: Arc<Notify>,
    client: Proxy<'static>,
    _server: Connection,
    _bus: PrivateBus,
}

async fn rig(owners: Arc<dyn Owners>) -> Rig {
    let bus = PrivateBus::start();
    let history: Shared = Arc::new(Mutex::new(History::new(Limits::default())));
    let chosen = Arc::new(Chosen(Mutex::new(ClipboardSettings::default())));
    let quit = Arc::new(Notify::new());
    let server = bus.connect().await;
    let service = Service::new(history.clone(), owners, Arc::new(NoPut))
        .with_settings(chosen.clone(), quit.clone());
    server.object_server().at(PATH, service).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let client = Proxy::new(&bus.connect().await, NAME, PATH, NAME)
        .await
        .unwrap();
    Rig {
        history,
        chosen,
        quit,
        client,
        _server: server,
        _bus: bus,
    }
}

fn keep(rig: &Rig, text: &str) {
    rig.history
        .lock()
        .unwrap()
        .offer(Content::Text(Zeroizing::new(text.to_owned())));
}

fn choose(rig: &Rig, settings: ClipboardSettings) {
    *rig.chosen.0.lock().unwrap() = settings;
}

async fn reload(rig: &Rig) -> zbus::Result<()> {
    rig.client.call("Reload", &()).await
}

async fn ended(rig: &Rig, wait: Duration) -> bool {
    tokio::time::timeout(wait, rig.quit.notified())
        .await
        .is_ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_limits_and_the_pause_are_read_again() {
    let rig = rig(Arc::new(Everyone)).await;
    for n in 0..15 {
        keep(&rig, &format!("copy {n}"));
    }
    choose(
        &rig,
        ClipboardSettings {
            entries: Some(10),
            pause: Some(true),
            ..ClipboardSettings::default()
        },
    );
    reload(&rig).await.unwrap();
    let history = rig.history.lock().unwrap();
    assert_eq!(history.len(), 10);
    assert!(history.is_paused());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pause_that_is_off_resumes() {
    let rig = rig(Arc::new(Everyone)).await;
    rig.history.lock().unwrap().set_paused(true);
    reload(&rig).await.unwrap();
    assert!(!rig.history.lock().unwrap().is_paused());
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_the_history_off_clears_it_and_ends_the_service() {
    let rig = rig(Arc::new(Everyone)).await;
    keep(&rig, "secret");
    choose(
        &rig,
        ClipboardSettings {
            enabled: Some(false),
            ..ClipboardSettings::default()
        },
    );
    reload(&rig).await.unwrap();
    assert!(rig.history.lock().unwrap().is_empty());
    assert!(ended(&rig, Duration::from_secs(5)).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_history_that_stays_on_does_not_end_the_service() {
    let rig = rig(Arc::new(Everyone)).await;
    reload(&rig).await.unwrap();
    assert!(!ended(&rig, Duration::from_millis(200)).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_an_owner_cannot_reload() {
    let rig = rig(Arc::new(Nobody)).await;
    keep(&rig, "kept");
    choose(
        &rig,
        ClipboardSettings {
            enabled: Some(false),
            ..ClipboardSettings::default()
        },
    );
    assert!(reload(&rig).await.is_err());
    assert_eq!(rig.history.lock().unwrap().len(), 1);
    assert!(!ended(&rig, Duration::from_millis(200)).await);
}
