use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use sysdeck_testutil::PrivateBus;
use zbus::{ObjectPath, Proxy};

use super::*;
use crate::sharer::Pending;

const SESSION: &str = "/org/freedesktop/portal/desktop/session/app/s1";
const REQUEST: &str = "/org/freedesktop/portal/desktop/request/app/r1";
const SCREEN: Stream = Stream {
    node: 42,
    position: (0, 0),
    size: (1920, 1080),
};

struct Fake {
    /// Whether the last program that started asked for the pointer in the picture.
    pointer: AtomicBool,
    answer: fn() -> Outcome,
    stopped: AtomicUsize,
}

impl Sharer for Fake {
    fn share<'a>(&'a self, _: &'a str, _: &'a str, pointer: bool, _: Withdrawn) -> Pending<'a> {
        self.pointer.store(pointer, Ordering::Relaxed);
        Box::pin(async { (self.answer)() })
    }

    fn stop(&self, _: &str) {
        self.stopped.fetch_add(1, Ordering::Relaxed);
    }
}

type Answer = (u32, HashMap<String, OwnedVariant>);

async fn served(answer: fn() -> Outcome) -> (Proxy<'static>, Arc<Fake>, Connection, PrivateBus) {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let fake = Arc::new(Fake {
        pointer: AtomicBool::new(false),
        answer,
        stopped: AtomicUsize::new(0),
    });
    serve(&server, fake.clone()).await.unwrap();
    let client = bus.connect().await;
    let interface = "org.freedesktop.impl.portal.ScreenCast";
    let proxy = Proxy::new(&client, NAME, PATH, interface).await.unwrap();
    (proxy, fake, server, bus)
}

fn path(text: &str) -> ObjectPath<'_> {
    ObjectPath::try_from(text).unwrap()
}

async fn create(proxy: &Proxy<'_>, session: &str) -> Answer {
    let options: HashMap<&str, Variant<'_>> = HashMap::new();
    let arguments = (path(REQUEST), path(session), "org.example", options);
    proxy.call("CreateSession", &arguments).await.unwrap()
}

async fn select(proxy: &Proxy<'_>, types: Option<u32>) -> u32 {
    select_with(proxy, types, None).await
}

async fn select_with(proxy: &Proxy<'_>, types: Option<u32>, cursor: Option<u32>) -> u32 {
    let mut options: HashMap<&str, Variant<'_>> = HashMap::new();
    if let Some(types) = types {
        options.insert("types", Variant::from(types));
    }
    if let Some(cursor) = cursor {
        options.insert("cursor_mode", Variant::from(cursor));
    }
    let arguments = (path(REQUEST), path(SESSION), "org.example", options);
    let answer: Answer = proxy.call("SelectSources", &arguments).await.unwrap();
    answer.0
}

async fn start(proxy: &Proxy<'_>) -> Answer {
    let options: HashMap<&str, Variant<'_>> = HashMap::new();
    let arguments = (path(REQUEST), path(SESSION), "org.example", "", options);
    proxy.call("Start", &arguments).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn it_says_what_it_offers() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Failed).await;
    assert_eq!(
        proxy
            .get_property::<u32>("AvailableSourceTypes")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        proxy
            .get_property::<u32>("AvailableCursorModes")
            .await
            .unwrap(),
        // Hidden and embedded; not as data on the side.
        3
    );
    assert_eq!(proxy.get_property::<u32>("version").await.unwrap(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_is_shared_after_creating_and_selecting() {
    let (proxy, fake, _server, _bus) = served(|| Outcome::Streams(vec![SCREEN])).await;
    assert_eq!(create(&proxy, SESSION).await.0, DONE);
    assert_eq!(select(&proxy, Some(1)).await, DONE);
    let (code, results) = start(&proxy).await;
    assert_eq!(code, DONE);
    let streams: Vec<(u32, HashMap<String, OwnedVariant>)> =
        results["streams"].clone().try_into().unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0].0, 42);
    assert_eq!(
        <(i32, i32)>::try_from(streams[0].1["size"].clone()).unwrap(),
        (1920, 1080)
    );
    assert_eq!(
        u32::try_from(streams[0].1["source_type"].clone()).unwrap(),
        1
    );
    assert_eq!(fake.stopped.load(Ordering::Relaxed), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_starts_before_the_sources_were_selected() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Streams(vec![SCREEN])).await;
    assert_eq!(create(&proxy, SESSION).await.0, DONE);
    assert_eq!(start(&proxy).await.0, OTHER);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_asks_for_no_screen_is_refused() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Failed).await;
    create(&proxy, SESSION).await;
    // Windows only: not offered.
    assert_eq!(select(&proxy, Some(2)).await, OTHER);
    // Not saying is asking for screens.
    assert_eq!(select(&proxy, None).await, DONE);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_saying_no_is_told_apart_from_a_failure() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Cancelled).await;
    create(&proxy, SESSION).await;
    select(&proxy, None).await;
    assert_eq!(start(&proxy).await.0, CANCELLED);
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Failed).await;
    create(&proxy, SESSION).await;
    select(&proxy, None).await;
    assert_eq!(start(&proxy).await.0, OTHER);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_streams_or_too_many_is_a_failure() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Streams(Vec::new())).await;
    create(&proxy, SESSION).await;
    select(&proxy, None).await;
    assert_eq!(start(&proxy).await.0, OTHER);
    let (proxy, _fake, _server, _bus) =
        served(|| Outcome::Streams(vec![SCREEN; MOST_STREAMS + 1])).await;
    create(&proxy, SESSION).await;
    select(&proxy, None).await;
    assert_eq!(start(&proxy).await.0, OTHER);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_path_outside_the_folders_is_refused() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Failed).await;
    assert_eq!(create(&proxy, "/org/other/session").await.0, OTHER);
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_a_session_stops_what_it_shared_and_frees_its_name() {
    let (proxy, fake, server, bus) = served(|| Outcome::Streams(vec![SCREEN])).await;
    create(&proxy, SESSION).await;
    select(&proxy, None).await;
    start(&proxy).await;
    let client = bus.connect().await;
    let session = Proxy::new(
        &client,
        NAME,
        SESSION,
        "org.freedesktop.impl.portal.Session",
    )
    .await
    .unwrap();
    session.call::<_, _, ()>("Close", &()).await.unwrap();
    assert_eq!(fake.stopped.load(Ordering::Relaxed), 1);
    // The name can be used again.
    assert_eq!(create(&proxy, SESSION).await.0, DONE);
    drop(server);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pointer_is_in_the_picture_only_if_the_program_asks() {
    for (cursor, wanted) in [(None, false), (Some(1), false), (Some(2), true)] {
        let (proxy, fake, _server, _bus) = served(|| Outcome::Streams(vec![SCREEN])).await;
        create(&proxy, SESSION).await;
        assert_eq!(select_with(&proxy, None, cursor).await, DONE);
        assert_eq!(start(&proxy).await.0, DONE);
        assert_eq!(fake.pointer.load(Ordering::Relaxed), wanted, "{cursor:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cursor_mode_that_is_not_offered_is_refused() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Failed).await;
    create(&proxy, SESSION).await;
    // The pointer as data on the side, both at once, and none of them.
    for cursor in [4, 3, 0, 8] {
        assert_eq!(
            select_with(&proxy, None, Some(cursor)).await,
            OTHER,
            "{cursor}"
        );
    }
}
