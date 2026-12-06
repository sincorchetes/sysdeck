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

#[tokio::test]
async fn the_watcher_stays_up_through_quiet_spells_and_ends_when_nobody_listens() {
    if matches!(Pulse.read().await, Err(Trouble::NoServer)) {
        return eprintln!("no PulseAudio server here: skipped");
    }
    let (sender, mut events) = tokio::sync::mpsc::channel(8);
    let watching = tokio::spawn(async move { Pulse.watch(sender).await });
    // Longer than the patience of the socket, so the quiet path is the one that runs.
    let quiet = tokio::time::timeout(std::time::Duration::from_secs(4), events.recv()).await;
    assert!(!watching.is_finished(), "it is still following: {quiet:?}");
    drop(events);
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), watching)
        .await
        .expect("it ends once the receiver is gone");
    assert_eq!(ended.unwrap(), Ok(()));
}

/// Changes the volume of the default output by one raw step (a 65536th of the loudest it can be,
/// which no one can hear) and puts it back. Run by hand: `cargo test -- --ignored`.
#[tokio::test]
#[ignore = "changes a volume by one raw step, and puts it back"]
async fn a_change_on_the_server_is_heard_by_the_watcher() {
    let Ok(snapshot) = Pulse.read().await else {
        return eprintln!("no PulseAudio server here: skipped");
    };
    let Some(output) = snapshot.devices.iter().find(|d| d.output && d.default) else {
        return eprintln!("no default output here: skipped");
    };
    let (target, original) = (output.target(), output.volume.clone());
    let nudged: Vec<u32> = original
        .iter()
        .map(|v| if *v > 0 { v - 1 } else { v + 1 })
        .collect();
    let (sender, mut events) = tokio::sync::mpsc::channel(8);
    let _watching = tokio::spawn(async move { Pulse.watch(sender).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    let change = Pulse
        .act(Action::Volume {
            target,
            raw: nudged,
        })
        .await;
    let heard = tokio::time::timeout(std::time::Duration::from_secs(3), events.recv()).await;
    let restore = Pulse
        .act(Action::Volume {
            target,
            raw: original,
        })
        .await;

    change.unwrap();
    restore.unwrap();
    assert!(
        matches!(heard, Ok(Some(()))),
        "the watcher heard the change"
    );
}
