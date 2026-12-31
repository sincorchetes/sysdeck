use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use sysdeck_owners::{Denied, Everyone};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, Proxy};
use zeroize::Zeroizing;

use super::*;
use crate::history::{Content, History, Limits};

struct Nobody;

impl Owners for Nobody {
    fn check(&self, _: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Err(Denied::NotOwner("/home/user/python3".into())) })
    }
}

#[derive(Default)]
pub(super) struct Offered(pub(super) Mutex<Vec<Content>>);

impl Put for Offered {
    fn put(&self, content: &Content) -> Result<(), String> {
        self.0.lock().unwrap().push(content.clone());
        Ok(())
    }
}

struct Failing;

impl Put for Failing {
    fn put(&self, _: &Content) -> Result<(), String> {
        Err("no clipboard".into())
    }
}

struct Rig {
    bus: PrivateBus,
    _server: Connection,
    history: Shared,
    client: Proxy<'static>,
}

async fn rig(owners: Arc<dyn Owners>, put: Arc<dyn Put>) -> Rig {
    let bus = PrivateBus::start();
    let history: Shared = Arc::new(Mutex::new(History::new(Limits::default())));
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Service::new(history.clone(), owners, put))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    let client = Proxy::new(&bus.connect().await, NAME, PATH, NAME)
        .await
        .unwrap();
    Rig {
        bus,
        _server: server,
        history,
        client,
    }
}

fn keep(rig: &Rig, text: &str) -> u64 {
    keep_in(&rig.history, text)
}

/// Keeps `text` in `history` as if it was copied, and gives its id.
pub(super) fn keep_in(history: &Shared, text: &str) -> u64 {
    history
        .lock()
        .unwrap()
        .offer(Content::Text(Zeroizing::new(text.to_owned())))
        .unwrap()
}

fn name(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, _, _) => name.to_string(),
        other => format!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_history_is_listed_newest_first_with_ids_and_labels() {
    let rig = rig(Arc::new(Everyone), Arc::new(Offered::default())).await;
    let one = keep(&rig, "one");
    let two = keep(&rig, "two");
    let rows: Vec<Row> = rig.client.call("List", &(10_u32,)).await.unwrap();
    assert_eq!(
        rows,
        [
            (two, "two".to_owned(), false),
            (one, "one".to_owned(), false)
        ]
    );
    let few: Vec<Row> = rig.client.call("List", &(1_u32,)).await.unwrap();
    assert_eq!(few.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_more_than_the_most_is_listed_whatever_is_asked() {
    let rig = rig(Arc::new(Everyone), Arc::new(Offered::default())).await;
    rig.history.lock().unwrap().set_limits(Limits {
        entries: 200,
        ..Limits::default()
    });
    for n in 0..150 {
        keep(&rig, &n.to_string());
    }
    let rows: Vec<Row> = rig.client.call("List", &(u32::MAX,)).await.unwrap();
    assert_eq!(rows.len(), MOST_LISTED as usize);
}

#[tokio::test(flavor = "multi_thread")]
async fn selecting_puts_the_content_back_and_an_unknown_entry_is_missing() {
    let put = Arc::new(Offered::default());
    let rig = rig(Arc::new(Everyone), put.clone()).await;
    let id = keep(&rig, "hello");
    rig.client.call::<_, _, ()>("Select", &(id,)).await.unwrap();
    assert_eq!(
        put.0.lock().unwrap().as_slice(),
        [Content::Text(Zeroizing::new("hello".to_owned()))]
    );
    let error = rig
        .client
        .call::<_, _, ()>("Select", &(99_u64,))
        .await
        .unwrap_err();
    assert!(name(&error).ends_with(".Missing"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clipboard_that_cannot_be_set_says_so() {
    let rig = rig(Arc::new(Everyone), Arc::new(Failing)).await;
    let id = keep(&rig, "x");
    let error = rig
        .client
        .call::<_, _, ()>("Select", &(id,))
        .await
        .unwrap_err();
    assert!(name(&error).ends_with(".Failed"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_entry_is_deleted_all_are_cleared_and_pausing_is_told() {
    let rig = rig(Arc::new(Everyone), Arc::new(Offered::default())).await;
    let one = keep(&rig, "one");
    keep(&rig, "two");
    rig.client
        .call::<_, _, ()>("Delete", &(one,))
        .await
        .unwrap();
    let error = rig
        .client
        .call::<_, _, ()>("Delete", &(one,))
        .await
        .unwrap_err();
    assert!(name(&error).ends_with(".Missing"));
    assert_eq!(rig.history.lock().unwrap().len(), 1);
    rig.client
        .call::<_, _, ()>("SetPaused", &(true,))
        .await
        .unwrap();
    assert!(rig.client.call::<_, _, bool>("Paused", &()).await.unwrap());
    assert!(rig.history.lock().unwrap().is_paused());
    rig.client
        .call::<_, _, ()>("SetPaused", &(false,))
        .await
        .unwrap();
    assert!(!rig.client.call::<_, _, bool>("Paused", &()).await.unwrap());
    rig.client.call::<_, _, ()>("Clear", &()).await.unwrap();
    assert!(rig.history.lock().unwrap().is_empty());
}

const METHODS: [&str; 7] = [
    "List",
    "Select",
    "Delete",
    "Clear",
    "SetPaused",
    "Paused",
    "Reload",
];

#[tokio::test(flavor = "multi_thread")]
async fn every_method_is_for_owners_only_so_a_new_one_has_to_be_listed_here() {
    let rig = rig(Arc::new(Nobody), Arc::new(Offered::default())).await;
    let introspect = Proxy::new(
        rig.client.connection(),
        NAME,
        PATH,
        "org.freedesktop.DBus.Introspectable",
    )
    .await
    .unwrap();
    let xml: String = introspect.call("Introspect", &()).await.unwrap();
    let ours = xml
        .split(&format!("<interface name=\"{NAME}\">"))
        .nth(1)
        .unwrap();
    let ours = ours.split("</interface>").next().unwrap();
    let mut found: Vec<&str> = ours
        .split("<method name=\"")
        .skip(1)
        .map(|part| part.split('"').next().unwrap())
        .collect();
    found.sort_unstable();
    let mut listed = METHODS.to_vec();
    listed.sort_unstable();
    assert_eq!(found, listed);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_no_owner_gets_nothing_and_changes_nothing() {
    let rig = rig(Arc::new(Nobody), Arc::new(Offered::default())).await;
    let id = keep(&rig, "secret thing");
    let c = &rig.client;
    let names = [
        name(
            &c.call::<_, _, Vec<Row>>("List", &(10_u32,))
                .await
                .unwrap_err(),
        ),
        name(&c.call::<_, _, ()>("Select", &(id,)).await.unwrap_err()),
        name(&c.call::<_, _, ()>("Delete", &(id,)).await.unwrap_err()),
        name(&c.call::<_, _, ()>("Clear", &()).await.unwrap_err()),
        name(&c.call::<_, _, ()>("SetPaused", &(true,)).await.unwrap_err()),
        name(&c.call::<_, _, bool>("Paused", &()).await.unwrap_err()),
        name(&c.call::<_, _, ()>("Reload", &()).await.unwrap_err()),
    ];
    assert!(names.iter().all(|n| n.ends_with(".NotOwner")), "{names:?}");
    let history = rig.history.lock().unwrap();
    assert_eq!(history.len(), 1);
    assert!(!history.is_paused());
    drop(history);
    let _ = &rig.bus;
}

#[tokio::test(flavor = "multi_thread")]
async fn pausing_clearing_and_deleting_are_told_and_a_failed_delete_is_not() {
    let rig = rig(Arc::new(Everyone), Arc::new(Offered::default())).await;
    let id = keep(&rig, "one");
    let mut changed = rig.client.receive_signal("Changed").await.unwrap();
    rig.client
        .call::<_, _, ()>("SetPaused", &(true,))
        .await
        .unwrap();
    assert!(told(&mut changed).await, "pausing");
    rig.client.call::<_, _, ()>("Delete", &(id,)).await.unwrap();
    assert!(told(&mut changed).await, "deleting");
    rig.client.call::<_, _, ()>("Clear", &()).await.unwrap();
    assert!(told(&mut changed).await, "clearing");
    let _ = rig.client.call::<_, _, ()>("Delete", &(id,)).await;
    assert!(
        !told(&mut changed).await,
        "a delete that failed changed nothing"
    );
}

/// Whether the next signal comes soon.
async fn told(stream: &mut zbus::proxy::SignalStream<'_>) -> bool {
    use futures_util::StreamExt;

    tokio::time::timeout(std::time::Duration::from_millis(800), stream.next())
        .await
        .is_ok_and(|signal| signal.is_some())
}
