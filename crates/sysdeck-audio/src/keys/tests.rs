use futures_util::future::BoxFuture;

use crate::model::{NORM, Target};

use super::*;

fn device(index: u32, output: bool, default: bool, level: u32) -> Device {
    Device {
        index,
        id: format!("device-{index}"),
        label: String::new(),
        output,
        volume: at_percent(&[NORM, NORM], level),
        muted: false,
        default,
        port: None,
    }
}

/// Two outputs and an input, the second output and the input being the ones in use.
fn machine(level: u32) -> Snapshot {
    Snapshot {
        server: String::new(),
        devices: vec![
            device(1, true, false, 40),
            device(2, true, true, level),
            device(3, false, true, 40),
        ],
        streams: vec![],
        cards: vec![],
    }
}

fn level_after(now: u32, key: Key) -> u32 {
    match plan(&machine(now), key) {
        Some(Action::Volume { target, raw }) => {
            assert_eq!(target, Target::Output(2));
            percent(&raw)
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_press_moves_the_default_output_to_the_next_five() {
    assert_eq!(level_after(42, Key::Up), 45);
    assert_eq!(level_after(42, Key::Down), 40);
    assert_eq!(level_after(0, Key::Down), 0);
}

#[test]
fn a_key_does_not_amplify_but_leaves_what_was_amplified() {
    assert_eq!(level_after(98, Key::Up), 100);
    assert_eq!(level_after(100, Key::Up), 100);
    assert_eq!(level_after(130, Key::Up), 130);
    assert_eq!(level_after(130, Key::Down), 125);
}

#[test]
fn muting_turns_over_the_output_or_the_microphone() {
    let mute = |target| {
        Some(Action::Mute {
            target,
            muted: true,
        })
    };
    assert_eq!(plan(&machine(50), Key::Mute), mute(Target::Output(2)));
    assert_eq!(plan(&machine(50), Key::MicMute), mute(Target::Input(3)));
}

#[test]
fn with_no_default_device_nothing_is_asked() {
    let mut snapshot = machine(50);
    snapshot.devices.retain(|device| !device.default);
    for key in [Key::Up, Key::Down, Key::Mute, Key::MicMute] {
        assert_eq!(plan(&snapshot, key), None);
    }
}

/// A server that has these devices and keeps what it is asked to do.
struct Server {
    snapshot: Snapshot,
    asked: std::sync::Mutex<Vec<Action>>,
}

impl Sound for Server {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async { Ok(self.snapshot.clone()) })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        self.asked.lock().unwrap().push(action);
        Box::pin(async { Ok(()) })
    }

    fn watch(&self, _: tokio::sync::mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn a_press_reads_the_server_and_asks_it_for_the_change() {
    let server = |snapshot| Server {
        snapshot,
        asked: std::sync::Mutex::default(),
    };
    let there = server(machine(50));
    let level = |percent, muted| Left::Level { percent, muted };
    assert_eq!(press_on(&there, Key::Mute).await.unwrap(), level(50, true));
    assert_eq!(press_on(&there, Key::Up).await.unwrap(), level(55, false));
    assert_eq!(
        press_on(&there, Key::MicMute).await.unwrap(),
        level(40, true)
    );
    assert_eq!(there.asked.lock().unwrap().len(), 3);

    let mut empty = machine(50);
    empty.devices.clear();
    let nothing = server(empty);
    assert!(press_on(&nothing, Key::Mute).await.is_err());
    assert!(nothing.asked.lock().unwrap().is_empty());
}

#[test]
fn the_noise_key_goes_to_the_filtered_microphone_and_back() {
    let mut snapshot = machine(50);
    // With no filtered microphone there is nothing to change.
    assert_eq!(plan(&snapshot, Key::NoiseCancel), None);

    let mut filtered = device(4, false, false, 100);
    filtered.id = NOISE_CANCELLING.to_owned();
    snapshot.devices.push(filtered);
    let to = |id: &str| {
        Some(Action::Default {
            output: false,
            id: id.to_owned(),
        })
    };
    let on = plan(&snapshot, Key::NoiseCancel);
    assert_eq!(on, to(NOISE_CANCELLING));
    assert_eq!(left(&snapshot, &on.unwrap()), Left::NoiseCancelling(true));

    for device in &mut snapshot.devices {
        if !device.output {
            device.default = device.id == NOISE_CANCELLING;
        }
    }
    let off = plan(&snapshot, Key::NoiseCancel);
    assert_eq!(off, to("device-3"));
    assert_eq!(left(&snapshot, &off.unwrap()), Left::NoiseCancelling(false));

    // Alone, there is nothing to go back to.
    snapshot.devices.retain(|d| d.output || d.default);
    assert_eq!(plan(&snapshot, Key::NoiseCancel), None);
}

#[test]
fn each_word_is_a_key() {
    assert_eq!(Key::parse("up"), Some(Key::Up));
    assert_eq!(Key::parse("down"), Some(Key::Down));
    assert_eq!(Key::parse("mute"), Some(Key::Mute));
    assert_eq!(Key::parse("mic-mute"), Some(Key::MicMute));
    assert_eq!(Key::parse("noise-cancel"), Some(Key::NoiseCancel));
    assert_eq!(Key::parse("louder"), None);
}
