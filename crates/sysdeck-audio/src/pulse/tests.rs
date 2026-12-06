//! Against the real server of the machine, when there is one: only reading, so the sound of
//! whoever runs the tests is never touched. Where there is no `pipewire-pulse` the test says so
//! and goes on.

use super::*;
use crate::model::{MAX_CARDS, MAX_DEVICES, MAX_STREAMS, plain};

#[tokio::test]
async fn the_real_server_is_read_into_bounded_clean_things() {
    let snapshot = match Pulse.read().await {
        Ok(snapshot) => snapshot,
        Err(Trouble::NoServer) => return eprintln!("no PulseAudio server here: skipped"),
        Err(other) => panic!("{other:?}"),
    };
    assert!(snapshot.devices.len() <= MAX_DEVICES);
    assert!(snapshot.streams.len() <= MAX_STREAMS);
    assert!(snapshot.cards.len() <= MAX_CARDS);
    for device in &snapshot.devices {
        assert!(plain(&device.id), "{device:?}");
        assert!(!device.label.chars().any(char::is_control));
        assert!(!device.volume.is_empty(), "{device:?}");
    }
    let outputs = snapshot.devices.iter().filter(|d| d.output);
    assert!(
        outputs.clone().count() == 0 || outputs.filter(|d| d.default).count() == 1,
        "exactly one default output: {:?}",
        snapshot.devices
    );
    assert!(
        snapshot
            .devices
            .iter()
            .all(|d| d.output || !d.id.ends_with(".monitor")),
        "monitors are left out"
    );
}

#[tokio::test]
async fn a_change_the_panel_should_never_send_is_refused_before_the_server_is_asked() {
    let bad = Action::Volume {
        target: crate::model::Target::Output(1),
        raw: vec![u32::MAX],
    };
    assert!(matches!(Pulse.act(bad).await, Err(Trouble::Other(_))));
}
