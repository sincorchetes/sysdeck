//! The box against the real service on a private bus: what it lists, and what it puts back.

use std::sync::{Arc, Mutex};

use sysdeck_clipboardd::{
    history::{Content, History, Limits},
    put::Put,
    service::{NAME, PATH, Service},
};
use sysdeck_owners::Everyone;
use sysdeck_testutil::PrivateBus;
use tokio::sync::mpsc::unbounded_channel;
use zeroize::Zeroizing;

use super::*;

#[derive(Default)]
struct Offered(Mutex<Vec<Content>>);

impl Put for Offered {
    fn put(&self, content: &Content) -> Result<(), String> {
        self.0.lock().unwrap().push(content.clone());
        Ok(())
    }
}

struct Rig {
    bus: PrivateBus,
    _server: Connection,
    history: Arc<Mutex<History>>,
    offered: Arc<Offered>,
}

async fn rig() -> Rig {
    rig_keeping(Limits::default()).await
}

async fn rig_keeping(limits: Limits) -> Rig {
    let bus = PrivateBus::start();
    let history = Arc::new(Mutex::new(History::new(limits)));
    let offered = Arc::new(Offered::default());
    let server = bus.connect().await;
    server
        .object_server()
        .at(
            PATH,
            Service::new(history.clone(), Arc::new(Everyone), offered.clone()),
        )
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    Rig {
        bus,
        _server: server,
        history,
        offered,
    }
}

fn copy(rig: &Rig, text: &str) {
    rig.history
        .lock()
        .unwrap()
        .offer(Content::Text(Zeroizing::new(text.to_owned())));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_lists_the_history_newest_first_by_label() {
    let rig = rig().await;
    copy(&rig, "first");
    copy(&rig, "second");
    let session = rig.bus.connect().await;
    let (_, entries) = open(&session).await.unwrap();
    let labels: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["second", "first"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_lists_no_more_than_the_most_entries() {
    let rig = rig_keeping(Limits {
        entries: 150,
        ..Limits::default()
    })
    .await;
    for n in 0..MOST_ENTRIES + 20 {
        copy(&rig, &format!("copy {n}"));
    }
    let session = rig.bus.connect().await;
    let (_, entries) = open(&session).await.unwrap();
    assert_eq!(entries.len(), MOST_ENTRIES);
    assert_eq!(entries[0].label, "copy 119");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_service_there_is_nothing_to_search() {
    let bus = PrivateBus::start();
    assert!(open(&bus.connect().await).await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_entry_is_put_back_by_its_id() {
    let rig = rig().await;
    copy(&rig, "first");
    copy(&rig, "second");
    let session = rig.bus.connect().await;
    let (history, entries) = open(&session).await.unwrap();
    let (acts, mut wanted) = unbounded_channel();
    acts.send(Act::Select(entries[1].id)).unwrap();
    assert!(act(&history, &mut wanted).await);
    assert_eq!(
        rig.offered.0.lock().unwrap().as_slice(),
        [Content::Text(Zeroizing::new("first".to_owned()))]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_entry_that_is_gone_is_not_put_back_and_the_failure_is_told() {
    let rig = rig().await;
    copy(&rig, "first");
    let session = rig.bus.connect().await;
    let (history, entries) = open(&session).await.unwrap();
    rig.history.lock().unwrap().clear();
    let (acts, mut wanted) = unbounded_channel();
    acts.send(Act::Select(entries[0].id)).unwrap();
    assert!(!act(&history, &mut wanted).await);
    assert!(rig.offered.0.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_chosen_ends_with_nothing_put_back() {
    let rig = rig().await;
    copy(&rig, "first");
    let session = rig.bus.connect().await;
    let (history, _) = open(&session).await.unwrap();
    let (acts, mut wanted) = unbounded_channel();
    acts.send(Act::Quit).unwrap();
    assert!(act(&history, &mut wanted).await);
    drop(acts);
    assert!(act(&history, &mut wanted).await);
    assert!(rig.offered.0.lock().unwrap().is_empty());
}
