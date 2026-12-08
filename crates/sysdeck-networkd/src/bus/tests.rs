//! The client against a fake `networkd` on a private bus.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;
use crate::model::tests::JSON;

type Log = Arc<Mutex<Vec<String>>>;

struct Networkd(Log);

#[interface(name = "org.freedesktop.network1.Manager")]
impl Networkd {
    fn describe(&self) -> String {
        JSON.to_owned()
    }

    fn reconfigure_link(&self, index: i32) {
        self.0.lock().unwrap().push(format!("reconfigure {index}"));
    }

    fn renew_link(&self, index: i32) {
        self.0.lock().unwrap().push(format!("renew {index}"));
    }

    fn reload(&self) {
        self.0.lock().unwrap().push("reload".into());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_interfaces_are_read_and_the_actions_reach_networkd() {
    let bus = PrivateBus::start();
    let log = Log::default();
    let _server = bus
        .builder()
        .name(SERVICE)
        .serve_at(PATH, Networkd(log.clone()))
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    assert_eq!(links(&client).await.unwrap()[0].name, "ens3");
    for action in [Action::Reconfigure(2), Action::Renew(2), Action::Reload] {
        act(&client, action).await.unwrap();
    }
    assert_eq!(*log.lock().unwrap(), ["reconfigure 2", "renew 2", "reload"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_networkd_nothing_is_asked_of_it() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    assert_eq!(links(&client).await, Err(Failure::NotRunning));
    assert!(act(&client, Action::Reload).await.is_err());
}
