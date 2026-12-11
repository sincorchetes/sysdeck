use std::collections::HashMap;
use std::sync::mpsc;

use futures_lite::StreamExt;
use smithay_client_toolkit::reexports::calloop::channel::{self, Channel};
use sysdeck_testutil::PrivateBus;
use zbus::{Proxy, Variant};

use super::*;

async fn served() -> (Proxy<'static>, Channel<Request>, Connection, PrivateBus) {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let (tell, requests) = channel::channel();
    serve(&server, tell).await.unwrap();
    let client = bus.connect().await;
    let proxy = Proxy::new(&client, NAME, PATH, NAME).await.unwrap();
    (proxy, requests, server, bus)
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
    let (proxy, requests, _server, _bus) = served().await;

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
    let (proxy, requests, _server, _bus) = served().await;

    let () = proxy.call("CloseNotification", &(7u32,)).await.unwrap();
    assert!(matches!(requests.try_recv(), Ok(Request::Close(7))));

    let can: Vec<String> = proxy.call("GetCapabilities", &()).await.unwrap();
    assert_eq!(can, ["body", "actions"]);
    let (name, _, _, spec): (String, String, String, String) =
        proxy.call("GetServerInformation", &()).await.unwrap();
    assert_eq!((name.as_str(), spec.as_str()), ("sysdeck-notifyd", "1.2"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_daemon_does_not_take_the_name() {
    let (_proxy, _requests, _server, bus) = served().await;
    let (tell, _other) = channel::channel();

    assert!(serve(&bus.connect().await, tell).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn programs_are_told_of_a_click_and_of_the_closing() {
    let (proxy, _requests, server, _bus) = served().await;
    let mut closed = proxy.receive_signal("NotificationClosed").await.unwrap();
    let mut clicked = proxy.receive_signal("ActionInvoked").await.unwrap();
    let mut activation = proxy.receive_signal("ActivationToken").await.unwrap();
    let (tell, outcomes) = mpsc::channel();
    report(server, outcomes);

    tell.send(Outcome::Clicked(3, Some("come".to_owned())))
        .unwrap();
    tell.send(Outcome::Closed(3, Why::Dismissed)).unwrap();

    let body: (u32, String) = clicked.next().await.unwrap().body().deserialize().unwrap();
    assert_eq!(body, (3, "default".to_owned()));
    let message = activation.next().await.unwrap();
    let body: (u32, String) = message.body().deserialize().unwrap();
    assert_eq!(body, (3, "come".to_owned()));
    let body: (u32, u32) = closed.next().await.unwrap().body().deserialize().unwrap();
    assert_eq!(body, (3, 2));
}
