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
    let register = |service: String| {
        let app = app.clone();
        async move {
            app.call_method(
                Some("org.kde.StatusNotifierWatcher"),
                "/StatusNotifierWatcher",
                Some("org.kde.StatusNotifierWatcher"),
                "RegisterStatusNotifierItem",
                &(service,),
            )
            .await
        }
    };
    assert!(register("not a name".to_owned()).await.is_err());
    for at in 0..watcher::MOST_ITEMS {
        assert!(register(format!("/item/{at}")).await.is_ok(), "{at}");
    }
    assert!(register("/one/more".to_owned()).await.is_err());
}
