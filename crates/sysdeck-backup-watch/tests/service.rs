//! `org.sysdeck.BackupWatch1` on a private bus: owners only, and what it says.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{StreamExt, future::BoxFuture};
use sysdeck_backup_watch::service::{NAME, PATH, Published, Service, announce};
use sysdeck_core::backups::summary::{Health, Summary};
use sysdeck_owners::{Denied, Everyone, Owners};
use sysdeck_testutil::PrivateBus;
use tokio::sync::mpsc::unbounded_channel;
use zbus::{Connection, Proxy};

struct Nobody;

impl Owners for Nobody {
    fn check(&self, _: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Err(Denied::NotOwner("/home/user/python3".into())) })
    }
}

struct Rig {
    _bus: PrivateBus,
    server: Connection,
    client: Proxy<'static>,
    published: Arc<Mutex<Published>>,
}

async fn rig(owners: Arc<dyn Owners>) -> Rig {
    let bus = PrivateBus::start();
    let published = Arc::new(Mutex::new(Published {
        reachable: true,
        summary: Summary {
            health: Health::Warn,
            late: 1,
            sources: 2,
            oldest_good_seconds: Some(90),
            ..Summary::default()
        },
    }));
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Service::new(published.clone(), owners))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    let client = Proxy::new(&bus.connect().await, NAME, PATH, NAME)
        .await
        .unwrap();
    Rig {
        _bus: bus,
        server,
        client,
        published,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_is_told_whether_the_service_answered_and_the_summary() {
    let rig = rig(Arc::new(Everyone)).await;
    let said: (bool, sysdeck_core::backups::summary::Wire) =
        rig.client.call("Status", &()).await.unwrap();
    assert_eq!(said, (true, (2, false, true, 90, 2, 1, 0, 0, 0, 0)));
    rig.published.lock().unwrap().reachable = false;
    let said: (bool, sysdeck_core::backups::summary::Wire) =
        rig.client.call("Status", &()).await.unwrap();
    assert!(!said.0, "and the summary is the last there was");
    assert_eq!(said.1.0, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_one_of_sysdecks_is_refused_and_told_why() {
    let rig = rig(Arc::new(Nobody)).await;
    let error = rig
        .client
        .call::<_, _, (bool, sysdeck_core::backups::summary::Wire)>("Status", &())
        .await
        .unwrap_err();
    let said = error.to_string();
    assert!(
        said.contains("NotOwner") && said.contains("python3"),
        "{said}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_signalled_with_nothing_in_it() {
    let rig = rig(Arc::new(Everyone)).await;
    let (to_the_bus, changes) = unbounded_channel();
    tokio::spawn(announce(rig.server.clone(), changes));
    let mut signals = rig.client.receive_signal("Changed").await.unwrap();
    to_the_bus.send(()).unwrap();
    let signal = tokio::time::timeout(Duration::from_secs(5), signals.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(signal.body().signature().to_string(), "");
}
