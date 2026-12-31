//! The wait between two readings: until UPower says that what the bar shows changed.

use std::collections::HashMap;
use std::time::Instant;

use sysdeck_testutil::PrivateBus;
use zbus::Variant;

use super::*;

/// Longer than a signal takes on a private bus.
const SHORT: Duration = Duration::from_millis(300);
/// What a test waits at most for what should come at once.
const LONG: Duration = Duration::from_secs(10);

struct Followed {
    bus: PrivateBus,
    upower: Connection,
    changes: Option<SignalStream<'static>>,
}

async fn followed() -> Followed {
    let bus = PrivateBus::start();
    let upower = bus.connect().await;
    upower.request_name(UPOWER).await.unwrap();
    let changes = Some(changes(&bus.connect().await).await.unwrap());
    Followed {
        bus,
        upower,
        changes,
    }
}

async fn says(upower: &Connection, names: &[&str]) {
    let values: HashMap<&str, Variant<'_>> =
        names.iter().map(|n| (*n, Variant::from(1.0))).collect();
    let none: Vec<&str> = Vec::new();
    upower
        .emit_signal(
            None::<&str>,
            BATTERY,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(DEVICE, values, none),
        )
        .await
        .unwrap();
}

/// How long the wait took.
async fn waited(changes: &mut Option<SignalStream<'static>>, longest: Duration) -> Duration {
    let start = Instant::now();
    next_change(changes, longest).await;
    start.elapsed()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_charge_ends_the_wait_at_once() {
    let mut f = followed().await;
    says(&f.upower, &["Percentage"]).await;

    assert!(waited(&mut f.changes, LONG).await < LONG / 2);
    assert!(f.changes.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_bar_does_not_show_waits_on_until_the_longest() {
    let mut f = followed().await;
    says(&f.upower, &["Energy", "TimeToEmpty"]).await;

    assert!(waited(&mut f.changes, SHORT).await >= SHORT);
    // A wait that ran out keeps following.
    assert!(f.changes.is_some());
    says(&f.upower, &["State"]).await;
    assert!(waited(&mut f.changes, LONG).await < LONG / 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn once_the_bus_is_gone_every_wait_is_the_longest() {
    let Followed {
        bus,
        upower,
        mut changes,
    } = followed().await;
    drop((upower, bus));

    waited(&mut changes, LONG).await;
    assert!(changes.is_none());
    assert!(waited(&mut changes, SHORT).await >= SHORT);
}
