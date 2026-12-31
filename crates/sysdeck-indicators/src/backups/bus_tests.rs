//! The indicator against a service on a private bus: read at its door with the real handshake (this
//! test program is the owner, as a probe of the test tells it), and followed by its signal on the
//! bus.

use std::time::Duration;

use sysdeck_core::{
    backup_watch::{self, PATH},
    backups::summary::{Health, Summary},
};
use sysdeck_owners::testing::open_door;
use sysdeck_testutil::{PrivateBus, TempDir};

use super::tests::{Fake, said, serve, wire};
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_not_there_has_no_icon() {
    let bus = PrivateBus::start();
    let runtime = TempDir::for_sockets("ind-bw-none");
    assert_eq!(read_on(&bus.connect().await, runtime.path()).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_service_that_is_there_says_at_its_door_how_the_backups_stand() {
    let bus = PrivateBus::start();
    let (_server, status) = serve(&bus, (true, wire(Summary::default()))).await;
    let runtime = TempDir::for_sockets("ind-bw-door");
    let at_the_door = status.clone();
    if open_door(backup_watch::PLACE, runtime.path(), PATH, move || {
        Fake(at_the_door.clone())
    })
    .is_err()
    {
        return;
    }
    let client = bus.connect().await;
    let read = async || read_on(&client, runtime.path()).await;
    assert_eq!(read().await, None, "nothing is backed up");
    let late = wire(Summary {
        late: 1,
        ..said(Health::Warn)
    });
    *status.lock().unwrap() = (true, late);
    assert_eq!(read().await, Some(State::Backups(Backups::Late(1))));
    *status.lock().unwrap() = (false, late);
    assert_eq!(read().await, Some(State::Backups(Backups::Unknown)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_whose_door_does_not_let_in_has_no_icon() {
    let bus = PrivateBus::start();
    let late = wire(Summary {
        late: 1,
        ..said(Health::Warn)
    });
    let (_server, _status) = serve(&bus, (true, late)).await;
    let runtime = TempDir::for_sockets("ind-bw-shut");
    // A socket that nobody listens on any more: the door is there and lets nobody in.
    let door = backup_watch::PLACE.path_in(runtime.path());
    std::fs::create_dir(door.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&door).unwrap());
    assert_eq!(read_on(&bus.connect().await, runtime.path()).await, None);
}

/// Waits for what `send` makes the follower tell, trying again while the follower subscribes.
async fn told_after(told: &mut mpsc::Receiver<()>, mut send: impl AsyncFnMut()) -> bool {
    for _ in 0..40 {
        send().await;
        if tokio::time::timeout(Duration::from_millis(250), told.recv())
            .await
            .is_ok_and(|told| told.is_some())
        {
            return true;
        }
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn the_signal_of_the_service_is_told_and_another_name_is_not() {
    let bus = PrivateBus::start();
    let (server, _status) = serve(&bus, (true, wire(said(Health::Ok)))).await;
    let connection = bus.connect().await;
    let (events, mut told) = mpsc::channel(1);
    let follower = tokio::spawn(async move { follow_on(&connection, &events).await });
    let emit = async || {
        server
            .emit_signal(
                Option::<&str>::None,
                PATH,
                "org.sysdeck.BackupWatch1",
                "Changed",
                &(),
            )
            .await
            .unwrap();
    };
    assert!(
        told_after(&mut told, emit).await,
        "a change of the backups was not told"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    while told.try_recv().is_ok() {}
    let other = bus.connect().await;
    other.request_name("org.example.Other").await.unwrap();
    let told = tokio::time::timeout(Duration::from_millis(600), told.recv()).await;
    follower.abort();
    assert!(told.is_err(), "the name of another program was told");
}

#[test]
fn what_the_maintenance_left_shows_when_no_source_says_worse() {
    let of = |summary: Summary| state_of(Some((true, wire(summary))));
    let shows = |backups| Some(State::Backups(backups));
    // The data found bad by a check or a restore test, with every source copied.
    let integrity = Summary {
        maintenance: Maintenance::Failed,
        ..said(Health::Error)
    };
    assert_eq!(of(integrity), shows(Backups::Integrity));
    // A source that fails comes first, with its number.
    let both = Summary {
        failing: 2,
        ..integrity
    };
    assert_eq!(of(both), shows(Backups::Failing(2)));
    // An error that is not the maintenance (the list, the profile) is still that.
    assert_eq!(of(said(Health::Error)), shows(Backups::Failing(0)));
    // A round that was cut is a warning that gives way to a copy that is late and to a disk that is away.
    let cut = Summary {
        maintenance: Maintenance::Interrupted,
        ..said(Health::Warn)
    };
    assert_eq!(of(cut), shows(Backups::Interrupted));
    assert_eq!(of(Summary { late: 1, ..cut }), shows(Backups::Late(1)));
    assert_eq!(of(Summary { offline: 2, ..cut }), shows(Backups::Away(2)));
    assert_eq!(
        of(Summary {
            running: true,
            ..cut
        }),
        shows(Backups::Interrupted),
        "a run that goes does not hide it"
    );
    // A round that went well, or none, adds nothing.
    let fine = Summary {
        maintenance: Maintenance::Ok,
        oldest_good_seconds: Some(60),
        ..said(Health::Ok)
    };
    assert_eq!(of(fine), shows(Backups::Fine(Some(60))));
    // What is old is not shown as now.
    assert_eq!(
        state_of(Some((false, wire(integrity)))),
        shows(Backups::Unknown)
    );
}

#[test]
fn a_maintenance_that_stopped_shows_after_what_is_worse_and_before_a_run_that_goes() {
    let of = |summary: Summary| state_of(Some((true, wire(summary))));
    let shows = |backups| Some(State::Backups(backups));
    let stopped = Summary {
        maintenance: Maintenance::Stale,
        ..said(Health::Warn)
    };
    assert_eq!(of(stopped), shows(Backups::Stale));
    assert_eq!(
        of(Summary {
            running: true,
            ..stopped
        }),
        shows(Backups::Stale),
        "a run that goes does not hide it"
    );
    assert_eq!(of(Summary { late: 1, ..stopped }), shows(Backups::Late(1)));
    assert_eq!(
        of(Summary {
            offline: 2,
            ..stopped
        }),
        shows(Backups::Away(2))
    );
    let failing = Summary {
        failing: 1,
        ..stopped
    };
    assert_eq!(
        of(Summary {
            health: Health::Error,
            ..failing
        }),
        shows(Backups::Failing(1))
    );
    assert_eq!(
        state_of(Some((false, wire(stopped)))),
        shows(Backups::Unknown),
        "what is old is not shown as now"
    );
}
