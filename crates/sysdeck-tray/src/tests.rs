use std::sync::mpsc;
use std::time::Duration;

use sysdeck_testutil::PrivateBus;
use zbus::object_server::SignalEmitter;

use super::*;

/// What an app of the tray serves.
struct App {
    title: &'static str,
    clicked: mpsc::Sender<(i32, i32)>,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl App {
    #[zbus(property)]
    fn id(&self) -> String {
        "test".to_owned()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        self.title.to_owned()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "Active".to_owned()
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        vec![(1, 1, vec![255, 255, 0, 0])]
    }

    fn activate(&self, x: i32, y: i32) {
        self.clicked.send((x, y)).unwrap();
    }

    #[zbus(signal)]
    async fn new_title(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

const PATH: &str = "/StatusNotifierItem";

async fn register(
    bus: &PrivateBus,
    name: &str,
    title: &'static str,
) -> (Connection, mpsc::Receiver<(i32, i32)>) {
    let (clicked, clicks) = mpsc::channel();
    let app = bus.connect().await;
    app.object_server()
        .at(PATH, App { title, clicked })
        .await
        .unwrap();
    app.request_name(name).await.unwrap();
    app.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(name,),
    )
    .await
    .unwrap();
    (app, clicks)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_is_told_when_it_registers_changes_is_clicked_and_leaves() {
    let bus = PrivateBus::start();
    let (told, events) = mpsc::channel();
    let tray = bus.connect().await;
    follow(tray.clone(), move |event| told.send(event).is_ok());
    // The thread needs a moment to be serving.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let next = || events.recv_timeout(Duration::from_secs(3)).unwrap();

    let (app, clicks) = register(&bus, "org.test.App", "First").await;
    let Event::Added(item) = next() else {
        panic!("not added");
    };
    assert_eq!((item.id.as_str(), item.title.as_str()), ("test", "First"));
    assert_eq!(item.status, Status::Active);
    assert_eq!(
        item.icon.as_ref().map(|i| i.pixels.clone()),
        Some(vec![0, 0, 255, 255])
    );

    // Dropped before the app leaves: it holds a clone of the connection.
    let emitter = SignalEmitter::new(&app, PATH).unwrap();
    App::new_title(&emitter).await.unwrap();
    drop(emitter);
    assert!(matches!(next(), Event::Changed(_)));

    ask(&tray, &item.address, Action::Activate, 7, 9);
    assert_eq!(clicks.recv_timeout(Duration::from_secs(3)).unwrap(), (7, 9));

    app.graceful_shutdown().await;
    assert_eq!(next(), Event::Removed(item.address));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_an_item_is_refused_and_the_items_are_bounded() {
    let bus = PrivateBus::start();
    let (told, _events) = mpsc::channel();
    follow(bus.connect().await, move |event| told.send(event).is_ok());
    tokio::time::sleep(Duration::from_millis(500)).await;

    let app = bus.connect().await;
    assert!(register_as(&app, "not a name").await.is_err());
    for at in 0..watcher::MOST_PER_OWNER {
        assert!(
            register_as(&app, &format!("/item/{at}")).await.is_ok(),
            "{at}"
        );
    }
    assert!(
        register_as(&app, "/one/more").await.is_err(),
        "one app has only so many"
    );

    let mut apps = vec![app];
    let others = watcher::MOST_ITEMS / watcher::MOST_PER_OWNER - 1;
    for _ in 0..others {
        let other = bus.connect().await;
        for at in 0..watcher::MOST_PER_OWNER {
            assert!(register_as(&other, &format!("/item/{at}")).await.is_ok());
        }
        apps.push(other);
    }
    let late = bus.connect().await;
    assert!(
        register_as(&late, "/item").await.is_err(),
        "the tray is full"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_does_not_register_a_name_that_another_holds() {
    let bus = PrivateBus::start();
    let (told, _events) = mpsc::channel();
    follow(bus.connect().await, move |event| told.send(event).is_ok());
    tokio::time::sleep(Duration::from_millis(500)).await;
    let holder = bus.connect().await;
    holder.request_name("org.test.Held").await.unwrap();

    let stranger = bus.connect().await;
    assert!(register_as(&stranger, "org.test.Held").await.is_err());
    let theirs = format!("{}", holder.unique_name().unwrap());
    assert!(register_as(&stranger, &theirs).await.is_err());
    assert!(register_as(&holder, "org.test.Held").await.is_ok());
}

/// An item that never says its title.
struct Silent;

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Silent {
    #[zbus(property)]
    async fn title(&self) -> String {
        futures_lite::future::pending().await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_that_never_answers_does_not_hold_the_others() {
    let bus = PrivateBus::start();
    let (told, events) = mpsc::channel();
    follow(bus.connect().await, move |event| told.send(event).is_ok());
    tokio::time::sleep(Duration::from_millis(500)).await;
    let silent = bus.connect().await;
    silent.object_server().at(PATH, Silent).await.unwrap();
    silent.request_name("org.test.Silent").await.unwrap();
    register_as(&silent, "org.test.Silent").await.unwrap();

    let (_app, _clicks) = register(&bus, "org.test.App", "Heard").await;
    let event = events.recv_timeout(Duration::from_secs(6)).unwrap();
    let Event::Added(item) = event else {
        panic!("not added");
    };
    assert_eq!(item.title, "Heard");
}

async fn register_as(app: &Connection, service: &str) -> zbus::Result<zbus::Message> {
    app.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(service,),
    )
    .await
}
