use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_core::{
    backup_watch::PATH,
    backups::summary::{Health, Maintenance, Summary, Wire},
    bar_indicators::Indicator,
};
use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;
use crate::icon::{Tone, glyph};

struct Fake(Arc<Mutex<Status>>);

#[interface(name = "org.sysdeck.BackupWatch1")]
impl Fake {
    async fn status(&self) -> Status {
        *self.0.lock().unwrap()
    }
}

fn wire(summary: Summary) -> Wire {
    summary.to_wire()
}

fn said(health: Health) -> Summary {
    Summary {
        health,
        sources: 4,
        ..Summary::default()
    }
}

async fn serve(bus: &PrivateBus, status: Status) -> (Connection, Arc<Mutex<Status>>) {
    let held = Arc::new(Mutex::new(status));
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Fake(held.clone()))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    (server, held)
}

#[test]
fn nothing_backed_up_or_nothing_said_is_no_icon_and_the_worst_is_what_shows() {
    let of = |reachable, summary| state_of(Some((reachable, wire(summary))));
    assert_eq!(state_of(None), None, "no service");
    assert_eq!(of(true, Summary::default()), None, "nothing is backed up");
    assert_eq!(of(false, Summary::default()), None);
    let mut invalid = wire(said(Health::Ok));
    invalid.0 = 9;
    assert_eq!(
        state_of(Some((true, invalid))),
        None,
        "what it would never say"
    );
    let fine = Summary {
        oldest_good_seconds: Some(7200),
        ..said(Health::Ok)
    };
    assert_eq!(
        of(true, fine),
        Some(State::Backups(Backups::Fine(Some(7200))))
    );
    assert_eq!(
        of(true, said(Health::Ok)),
        Some(State::Backups(Backups::Fine(None))),
        "nothing copied yet"
    );
    let running = Summary {
        running: true,
        ..fine
    };
    assert_eq!(of(true, running), Some(State::Backups(Backups::Running)));
    let late = Summary {
        late: 2,
        ..said(Health::Warn)
    };
    assert_eq!(
        of(
            true,
            Summary {
                running: true,
                ..late
            }
        ),
        Some(State::Backups(Backups::Late(2))),
        "trouble is shown over a run that goes"
    );
    let away = Summary {
        offline: 1,
        ..said(Health::Warn)
    };
    assert_eq!(of(true, away), Some(State::Backups(Backups::Away(1))));
    let both = Summary {
        late: 1,
        offline: 1,
        ..said(Health::Warn)
    };
    assert_eq!(of(true, both), Some(State::Backups(Backups::Late(1))));
    let failing = Summary {
        failing: 3,
        late: 1,
        ..said(Health::Error)
    };
    assert_eq!(of(true, failing), Some(State::Backups(Backups::Failing(3))));
    let trouble = said(Health::Error);
    assert_eq!(of(true, trouble), Some(State::Backups(Backups::Failing(0))));
    assert_eq!(
        of(false, failing),
        Some(State::Backups(Backups::Unknown)),
        "what is old is not shown as if it were now"
    );
}

#[test]
fn the_icon_is_the_drive_in_the_color_of_how_urgent_it_is() {
    let icon = |state| State::Backups(state).icon();
    for (state, tone) in [
        (Backups::Fine(Some(60)), Tone::Muted),
        (Backups::Fine(None), Tone::Muted),
        (Backups::Unknown, Tone::Muted),
        (Backups::Running, Tone::Accent),
        (Backups::Late(1), Tone::Warn),
        (Backups::Away(1), Tone::Warn),
        (Backups::Failing(1), Tone::Bad),
        (Backups::Failing(0), Tone::Bad),
        (Backups::Integrity, Tone::Bad),
        (Backups::Interrupted, Tone::Warn),
        (Backups::Stale, Tone::Warn),
    ] {
        assert_eq!(
            (icon(state).glyph, icon(state).tone),
            (glyph::BACKUP, tone),
            "{state:?}"
        );
    }
    assert_eq!(glyph::BACKUP, '\u{f187}', "the icon of the panel");
    assert_eq!(
        State::Backups(Backups::Running).indicator(),
        Indicator::Backups
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_not_there_has_no_icon() {
    let bus = PrivateBus::start();
    assert_eq!(read_on(&bus.connect().await).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_service_that_is_there_says_how_the_backups_stand() {
    let bus = PrivateBus::start();
    let (_server, status) = serve(&bus, (true, wire(Summary::default()))).await;
    let client = bus.connect().await;
    assert_eq!(read_on(&client).await, None, "nothing is backed up");
    *status.lock().unwrap() = (
        true,
        wire(Summary {
            late: 1,
            ..said(Health::Warn)
        }),
    );
    assert_eq!(
        read_on(&client).await,
        Some(State::Backups(Backups::Late(1)))
    );
    *status.lock().unwrap() = (
        false,
        wire(Summary {
            late: 1,
            ..said(Health::Warn)
        }),
    );
    assert_eq!(
        read_on(&client).await,
        Some(State::Backups(Backups::Unknown))
    );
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
