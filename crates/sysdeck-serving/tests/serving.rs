//! What `serving` gives: a connection that answers at once, with nothing of ours left on it.
//!
//! That the object server listens *before* the first message is read is what zbus does for a
//! connection built with an object, and no test here can hold the task of zbus back to show
//! the other order. These check that the connection went that way: the object server runs
//! though nothing was asked of it, and the object that started it is gone.

use std::time::Duration;

use sysdeck_serving::serving;
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, interface};

const PEER: &str = "org.freedesktop.DBus.Peer";
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";
const WAIT: Duration = Duration::from_secs(20);

struct Hello;

#[interface(name = "org.sysdeck.Test.Hello1")]
impl Hello {
    #[expect(clippy::unused_self, reason = "a method of the interface")]
    fn hello(&self) -> &'static str {
        "hello"
    }
}

async fn described(client: &Connection, to: Option<&str>, path: &str) -> zbus::Result<String> {
    let call = client.call_method(to, path, Some(INTROSPECTABLE), "Introspect", &());
    let reply = tokio::time::timeout(WAIT, call).await.expect("an answer");
    reply.and_then(|message| message.body().deserialize::<String>())
}

#[tokio::test]
async fn the_object_server_runs_though_nothing_was_asked_of_it() {
    let bus = PrivateBus::start();
    let server = serving(bus.builder()).await.unwrap();
    let name = server.unique_name().unwrap().to_string();
    let client = bus.builder().build().await.unwrap();

    let ping = client.call_method(Some(name.as_str()), "/", Some(PEER), "Ping", &());

    tokio::time::timeout(WAIT, ping)
        .await
        .expect("the object server listens")
        .unwrap();
}

#[tokio::test]
async fn what_is_registered_afterwards_is_served() {
    let bus = PrivateBus::start();
    let server = serving(bus.builder()).await.unwrap();
    server.object_server().at("/hello", Hello).await.unwrap();
    let name = server.unique_name().unwrap().to_string();
    let client = bus.connect().await;

    let call = client.call_method(
        Some(name.as_str()),
        "/hello",
        Some("org.sysdeck.Test.Hello1"),
        "Hello",
        &(),
    );
    let reply = tokio::time::timeout(WAIT, call).await.expect("an answer");

    let said: String = reply.unwrap().body().deserialize().unwrap();
    assert_eq!(said, "hello");
}

#[tokio::test]
async fn the_object_that_started_the_object_server_is_not_left_on_the_connection() {
    let bus = PrivateBus::start();
    let server = serving(bus.builder()).await.unwrap();
    let name = server.unique_name().unwrap().to_string();
    let client = bus.connect().await;

    let root = described(&client, Some(&name), "/").await.unwrap();
    let place = described(&client, Some(&name), "/org/sysdeck/Serving").await;

    assert!(!root.contains("sysdeck"), "{root}");
    assert!(
        place.map_or(true, |xml| !xml.contains("org.sysdeck.Serving1")),
        "the placeholder is still there"
    );
}
