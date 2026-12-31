use std::sync::{Arc, Mutex};

use sysdeck_core::{
    backup_watch::PATH,
    backups::summary::{Health, Summary, Wire},
    bar_indicators::Indicator,
};
use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;
use crate::icon::{Tone, glyph};

pub(super) struct Fake(pub(super) Arc<Mutex<Status>>);

#[interface(name = "org.sysdeck.BackupWatch1")]
impl Fake {
    async fn status(&self) -> Status {
        *self.0.lock().unwrap()
    }
}

pub(super) fn wire(summary: Summary) -> Wire {
    summary.to_wire()
}

pub(super) fn said(health: Health) -> Summary {
    Summary {
        health,
        sources: 4,
        ..Summary::default()
    }
}

pub(super) async fn serve(bus: &PrivateBus, status: Status) -> (Connection, Arc<Mutex<Status>>) {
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
