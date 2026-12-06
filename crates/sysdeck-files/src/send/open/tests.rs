//! The OpenURI portal on a private bus: it writes down what it was asked and answers, after a
//! moment, as the user would (opened, gave up) or not at all.

use std::{
    collections::HashMap,
    os::{fd::AsRawFd, unix::fs::symlink},
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, Fd, OwnedObjectPath, OwnedVariant, interface, message::Header};

use super::*;
use crate::scratch::Scratch;

const SOON: Duration = Duration::from_secs(5);

/// What the portal was asked for: what the file held, whether it may be written, whether to ask.
type Seen = (String, bool, bool);

struct FakePortal {
    seen: Arc<Mutex<Vec<Seen>>>,
    answer: Option<u32>,
    runtime: tokio::runtime::Handle,
}

#[interface(name = "org.freedesktop.portal.OpenURI")]
impl FakePortal {
    async fn open_file(
        &self,
        _window: String,
        fd: Fd<'_>,
        options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let flag = |name: &str| {
            options
                .get(name)
                .and_then(|v| v.downcast_ref::<bool>().ok())
                .unwrap_or_default()
        };
        let content = std::fs::read_to_string(format!("/proc/self/fd/{}", fd.as_raw_fd()))
            .unwrap_or_default();
        self.seen
            .lock()
            .unwrap()
            .push((content, flag("writable"), flag("ask")));
        let sender = header
            .sender()
            .map(|s| s.as_str().trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let token = options
            .get("handle_token")
            .and_then(|v| v.downcast_ref::<&str>().ok().map(str::to_owned))
            .unwrap_or_default();
        let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        if let Some(code) = self.answer {
            let (connection, at) = (connection.clone(), path.clone());
            self.runtime.spawn(async move {
                tokio::time::sleep(Duration::from_millis(30)).await;
                let results = HashMap::<String, OwnedVariant>::new();
                let _ = connection
                    .emit_signal(
                        None::<&str>,
                        at,
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(code, results),
                    )
                    .await;
            });
        }
        Ok(OwnedObjectPath::try_from(path).unwrap())
    }
}

struct Fake {
    _bus: PrivateBus,
    _service: Connection,
    client: Connection,
    seen: Arc<Mutex<Vec<Seen>>>,
}

async fn fake(answer: Option<u32>) -> Fake {
    let bus = PrivateBus::start();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let portal = FakePortal {
        seen: seen.clone(),
        answer,
        runtime: tokio::runtime::Handle::current(),
    };
    let service = bus
        .builder()
        .name("org.freedesktop.portal.Desktop")
        .serve_at("/org/freedesktop/portal/desktop", portal)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Fake {
        _bus: bus,
        _service: service,
        client,
        seen,
    }
}

#[tokio::test]
async fn the_file_goes_as_an_open_descriptor_read_only_and_the_program_is_the_users() {
    let scratch = Scratch::new();
    let file = scratch.file("a.txt", "hello");
    let fake = fake(Some(0)).await;
    assert_eq!(open(SOON, &fake.client, &file, false).await, Ok(()));
    assert_eq!(
        *fake.seen.lock().unwrap(),
        [("hello".to_owned(), false, false)]
    );
}

#[tokio::test]
async fn choosing_asks_the_portal_to_ask() {
    let scratch = Scratch::new();
    let fake = fake(Some(0)).await;
    open(SOON, &fake.client, &scratch.file("a", "x"), true)
        .await
        .unwrap();
    assert!(fake.seen.lock().unwrap()[0].2);
}

#[tokio::test]
async fn a_user_who_gives_up_and_a_portal_with_no_program_are_told_apart() {
    let scratch = Scratch::new();
    let file = scratch.file("a", "x");
    let gave_up = fake(Some(1)).await;
    assert_eq!(
        open(SOON, &gave_up.client, &file, false).await,
        Err(Trouble::Cancelled)
    );
    let failed = fake(Some(2)).await;
    assert_eq!(
        open(SOON, &failed.client, &file, false).await,
        Err(Trouble::NoApplication)
    );
}

#[tokio::test]
async fn a_portal_that_never_answers_is_given_up() {
    let scratch = Scratch::new();
    let silent = fake(None).await;
    let result = open(
        Duration::from_millis(300),
        &silent.client,
        &scratch.file("a", "x"),
        false,
    )
    .await;
    assert!(
        matches!(&result, Err(Trouble::Other(m)) if m.contains("did not answer")),
        "{result:?}"
    );
}

#[tokio::test]
async fn what_is_not_a_regular_file_is_never_opened_and_the_portal_is_not_asked() {
    let scratch = Scratch::new();
    let real = scratch.file("a", "x");
    std::fs::create_dir(scratch.path("dir")).unwrap();
    symlink(&real, scratch.path("link")).unwrap();
    let fake = fake(Some(0)).await;
    for bad in [
        scratch.path("dir"),
        scratch.path("link"),
        scratch.path("missing"),
    ] {
        let result = open(SOON, &fake.client, &bad, false).await;
        assert!(
            matches!(result, Err(Trouble::Other(_))),
            "{bad:?}: {result:?}"
        );
    }
    assert!(fake.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn no_portal_on_the_bus_is_told_as_such() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    let scratch = Scratch::new();
    assert_eq!(
        open(SOON, &client, &scratch.file("a", "x"), false).await,
        Err(Trouble::NoPortal)
    );
}
