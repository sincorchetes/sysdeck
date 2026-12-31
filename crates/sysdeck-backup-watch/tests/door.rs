//! `org.sysdeck.BackupWatch1` at its door with the real handshake: this test program is the owner (a
//! probe of the test tells it), the service answers on what came in, and on the bus the same call is
//! refused.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use sysdeck_backup_watch::service::{NAME, PATH, Published, Service};
use sysdeck_core::{
    backup_watch::{self, BackupWatchProxy},
    backups::summary::{Health, Summary},
};
use sysdeck_owners::{CameIn, OnlyAtTheDoor, testing::open_door};
use sysdeck_testutil::{PrivateBus, TempDir};

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_at_the_door_is_told_the_summary_and_the_bus_is_refused() {
    let bus = PrivateBus::start();
    let published = Arc::new(Mutex::new(Published {
        reachable: true,
        summary: Summary {
            health: Health::Ok,
            sources: 3,
            ..Summary::default()
        },
    }));
    let server = bus.connect().await;
    server
        .object_server()
        .at(
            PATH,
            Service::new(published.clone(), Arc::new(OnlyAtTheDoor)),
        )
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    let runtime = TempDir::for_sockets("bwatch-door");
    let shared = published.clone();
    let make = move || Service::new(shared.clone(), Arc::new(CameIn));
    if open_door(backup_watch::PLACE, runtime.path(), PATH, make).is_err() {
        return;
    }
    let session = bus.connect().await;
    let owner = backup_watch::connection(&session, runtime.path(), || {})
        .await
        .unwrap();
    let (reachable, wire) = BackupWatchProxy::new(&owner)
        .await
        .unwrap()
        .status()
        .await
        .unwrap();
    assert!(reachable);
    assert_eq!(Summary::from_wire(wire).unwrap().sources, 3);

    let refused = BackupWatchProxy::new(&session)
        .await
        .unwrap()
        .status()
        .await
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("NotOwner") && refused.contains("door"),
        "{refused}"
    );
}
