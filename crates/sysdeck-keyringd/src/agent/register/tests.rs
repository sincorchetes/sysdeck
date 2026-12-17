use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;

type Calls = Arc<Mutex<Vec<String>>>;

/// What NetworkManager has for agents: it says which of its two methods it knows.
struct Manager {
    calls: Calls,
    knows_capabilities: bool,
}

#[interface(name = "org.freedesktop.NetworkManager.AgentManager")]
impl Manager {
    fn register_with_capabilities(&self, identifier: String, capabilities: u32) -> fdo::Result<()> {
        if !self.knows_capabilities {
            return Err(fdo::Error::UnknownMethod("RegisterWithCapabilities".into()));
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("with {identifier} {capabilities}"));
        Ok(())
    }

    fn register(&self, identifier: String) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("plain {identifier}"));
    }
}

async fn networkmanager(bus: &PrivateBus, calls: &Calls, knows: bool) -> Connection {
    let nm = bus.connect().await;
    nm.object_server()
        .at(
            MANAGER_PATH,
            Manager {
                calls: calls.clone(),
                knows_capabilities: knows,
            },
        )
        .await
        .unwrap();
    nm.request_name(SERVICE).await.unwrap();
    nm
}

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_says_who_it_is_and_that_it_takes_the_hints_of_a_vpn() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let _nm = networkmanager(&bus, &calls, true).await;
    register(&bus.connect().await).await.unwrap();
    assert_eq!(*calls.lock().unwrap(), ["with org.sysdeck.keyring 1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_networkmanager_gets_the_plain_registration() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let _nm = networkmanager(&bus, &calls, false).await;
    register(&bus.connect().await).await.unwrap();
    assert_eq!(*calls.lock().unwrap(), ["plain org.sysdeck.keyring"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_networkmanager_it_says_so() {
    let bus = PrivateBus::start();
    assert!(register(&bus.connect().await).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_registers_when_networkmanager_is_there_and_every_time_it_comes_back() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let agent = bus.connect().await;
    let watching = tokio::spawn({
        let agent = agent.clone();
        async move { keep_registered(&agent).await }
    });
    // Not there yet: nothing is said.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(calls.lock().unwrap().is_empty());
    let nm = networkmanager(&bus, &calls, true).await;
    let seen = calls.clone();
    until("registered", move || seen.lock().unwrap().len() == 1).await;
    // It goes and comes back, as it does when it restarts.
    drop(nm);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let _nm = networkmanager(&bus, &calls, true).await;
    let seen = calls.clone();
    until("registered again", move || seen.lock().unwrap().len() == 2).await;
    watching.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_networkmanager_that_was_there_before_is_told_at_once() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let _nm = networkmanager(&bus, &calls, true).await;
    let agent = bus.connect().await;
    let watching = tokio::spawn(async move { keep_registered(&agent).await });
    let seen = calls.clone();
    until("registered", move || seen.lock().unwrap().len() == 1).await;
    watching.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn another_name_appearing_is_not_networkmanager_coming_back() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let _nm = networkmanager(&bus, &calls, true).await;
    let agent = bus.connect().await;
    let watching = tokio::spawn(async move { keep_registered(&agent).await });
    let seen = calls.clone();
    until("registered", move || seen.lock().unwrap().len() == 1).await;
    let other = bus.connect().await;
    other.request_name("org.example.Other").await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        calls.lock().unwrap().len(),
        1,
        "told again for another name"
    );
    watching.abort();
}
