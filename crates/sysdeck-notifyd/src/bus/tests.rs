use std::collections::HashMap;
use std::sync::mpsc;

use futures_lite::StreamExt;
use sysdeck_testutil::PrivateBus;
use sysdeck_wayland::reexports::calloop::channel::{self, Channel};
use zbus::{Proxy, Variant};

use super::*;

struct Served {
    proxy: Proxy<'static>,
    requests: Channel<Request>,
    server: Connection,
    owners: Arc<Mutex<Owners>>,
    bus: PrivateBus,
}

async fn served() -> Served {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let (tell, requests) = channel::channel();
    let owners = Arc::default();
    serve(&server, tell, Arc::clone(&owners)).await.unwrap();
    let proxy = proxy_on(&bus).await;
    Served {
        proxy,
        requests,
        server,
        owners,
        bus,
    }
}

/// A program of its own: a connection of its own to the bus.
async fn proxy_on(bus: &PrivateBus) -> Proxy<'static> {
    let client = bus.connect().await;
    Proxy::new(&client, NAME, PATH, NAME).await.unwrap()
}

async fn notify(proxy: &Proxy<'_>, replaces: u32, summary: &str) -> u32 {
    let hints: HashMap<&str, Variant<'_>> = HashMap::new();
    let arguments = (
        "mail",
        replaces,
        "",
        summary,
        "body",
        Vec::<&str>::new(),
        hints,
        -1i32,
    );
    proxy.call("Notify", &arguments).await.unwrap()
}

fn shown(requests: &Channel<Request>) -> (u32, String) {
    match requests.try_recv() {
        Ok(Request::Show(id, notice)) => (id, notice.summary),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_notification_has_an_id_and_a_replacement_keeps_it() {
    let Served {
        proxy,
        requests,
        server: _server,
        bus: _bus,
        ..
    } = served().await;

    let first = notify(&proxy, 0, "one").await;
    let second = notify(&proxy, 0, "two").await;
    assert_ne!(first, second);
    assert_ne!(first, 0);
    assert_eq!(notify(&proxy, first, "again").await, first);

    assert_eq!(shown(&requests), (first, "one".to_owned()));
    assert_eq!(shown(&requests), (second, "two".to_owned()));
    assert_eq!(shown(&requests), (first, "again".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_can_close_it_and_ask_what_we_do() {
    let Served {
        proxy,
        requests,
        server: _server,
        bus: _bus,
        ..
    } = served().await;

    let id = notify(&proxy, 0, "one").await;
    shown(&requests);
    let () = proxy.call("CloseNotification", &(id,)).await.unwrap();
    assert!(matches!(requests.try_recv(), Ok(Request::Close(closed)) if closed == id));

    let can: Vec<String> = proxy.call("GetCapabilities", &()).await.unwrap();
    assert_eq!(can, ["body", "actions"]);
    let (name, _, _, spec): (String, String, String, String) =
        proxy.call("GetServerInformation", &()).await.unwrap();
    assert_eq!((name.as_str(), spec.as_str()), ("sysdeck-notifyd", "1.2"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_daemon_does_not_take_the_name() {
    let Served {
        server: _server,
        bus,
        ..
    } = served().await;
    let (tell, _other) = channel::channel();

    let owners = Arc::default();
    assert!(serve(&bus.connect().await, tell, owners).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn another_program_neither_replaces_nor_closes_a_notification() {
    let Served {
        proxy,
        requests,
        server: _server,
        bus,
        ..
    } = served().await;
    let stranger = proxy_on(&bus).await;

    let mine = notify(&proxy, 0, "mine").await;
    shown(&requests);
    let theirs = notify(&stranger, mine, "theirs").await;
    assert_ne!(theirs, mine, "it is shown as a new one");
    assert_eq!(shown(&requests), (theirs, "theirs".to_owned()));

    let () = stranger.call("CloseNotification", &(mine,)).await.unwrap();
    assert!(requests.try_recv().is_err(), "nothing is closed");
}

#[tokio::test(flavor = "multi_thread")]
async fn programs_are_told_of_a_click_and_of_the_closing() {
    let Served {
        proxy,
        requests,
        server,
        owners,
        bus: _bus,
    } = served().await;
    let id = notify(&proxy, 0, "one").await;
    shown(&requests);
    let mut closed = proxy.receive_signal("NotificationClosed").await.unwrap();
    let mut clicked = proxy.receive_signal("ActionInvoked").await.unwrap();
    let mut activation = proxy.receive_signal("ActivationToken").await.unwrap();
    let (tell, outcomes) = mpsc::channel();
    report(server, outcomes, Arc::clone(&owners));

    tell.send(Outcome::Clicked(id, Some("come".to_owned())))
        .unwrap();
    tell.send(Outcome::Closed(id, Why::Dismissed)).unwrap();

    let body: (u32, String) = clicked.next().await.unwrap().body().deserialize().unwrap();
    assert_eq!(body, (id, "default".to_owned()));
    let message = activation.next().await.unwrap();
    let body: (u32, String) = message.body().deserialize().unwrap();
    assert_eq!(body, (id, "come".to_owned()));
    let body: (u32, u32) = closed.next().await.unwrap().body().deserialize().unwrap();
    assert_eq!(body, (id, 2));
    let known = owners.lock().unwrap().of(id).map(str::to_owned);
    assert_eq!(known, None, "a closed one is forgotten");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_said_of_a_notification_goes_to_its_program_alone() {
    let Served {
        proxy,
        requests,
        server,
        owners,
        bus,
    } = served().await;
    let stranger = proxy_on(&bus).await;
    let id = notify(&proxy, 0, "one").await;
    shown(&requests);
    // A plain match rule, as a program listens: without its own sender in it.
    let mut overheard = stranger.receive_signal("ActionInvoked").await.unwrap();
    let mut heard = proxy.receive_signal("ActionInvoked").await.unwrap();
    let (tell, outcomes) = mpsc::channel();
    report(server, outcomes, owners);

    tell.send(Outcome::Clicked(id, None)).unwrap();
    heard.next().await.unwrap();
    let late = tokio::time::timeout(std::time::Duration::from_millis(300), overheard.next());
    assert!(late.await.is_err(), "the other program heard nothing");
}
