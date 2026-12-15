use super::*;

fn device(index: u32, output: bool, default: bool, volume: u32, muted: bool) -> Device {
    Device {
        index,
        id: format!("device-{index}"),
        label: format!("Device {index}"),
        output,
        volume: vec![volume, volume],
        muted,
        default,
        port: None,
    }
}

fn snapshot(devices: Vec<Device>) -> Snapshot {
    Snapshot {
        server: String::new(),
        devices,
        streams: vec![],
        cards: vec![],
    }
}

fn desk() -> Snapshot {
    snapshot(vec![
        device(1, true, false, 0x10000, false),
        device(2, true, true, 0x8000, false),
        device(7, false, true, 0x10000, true),
    ])
}

#[test]
fn the_view_has_the_level_of_the_output_in_use_the_microphone_and_every_output() {
    let view = view_of(&desk()).unwrap();
    assert_eq!(
        view.output,
        Output {
            percent: 50,
            muted: false
        }
    );
    assert_eq!(view.input.map(|input| input.muted), Some(true));
    let ids: Vec<_> = view
        .outputs
        .iter()
        .map(|c| (&c.id[..], c.default))
        .collect();
    assert_eq!(ids, [("device-1", false), ("device-2", true)]);
}

#[test]
fn with_no_output_in_use_there_is_no_view_and_no_microphone_is_no_problem() {
    assert_eq!(view_of(&snapshot(vec![])), None);
    let only = snapshot(vec![device(2, true, true, 0x10000, false)]);
    assert_eq!(view_of(&only).unwrap().input, None);
}

#[test]
fn a_mute_goes_to_the_output_or_the_microphone_in_use() {
    let mute = |output| {
        action_of(
            &desk(),
            &Change::Mute {
                output,
                muted: true,
            },
        )
    };
    assert_eq!(
        mute(true),
        Some(Action::Mute {
            target: Target::Output(2),
            muted: true
        })
    );
    assert_eq!(
        mute(false),
        Some(Action::Mute {
            target: Target::Input(7),
            muted: true
        })
    );
}

#[test]
fn a_step_moves_the_output_in_use_five_percent_and_keeps_the_balance() {
    let up = action_of(&desk(), &Change::Step { up: true }).unwrap();
    let Action::Volume { target, raw } = up else {
        panic!("a volume")
    };
    assert_eq!(target, Target::Output(2));
    assert_eq!(percent(&raw), 55);
    let down = action_of(&desk(), &Change::Step { up: false }).unwrap();
    let Action::Volume { raw, .. } = down else {
        panic!("a volume")
    };
    assert_eq!(percent(&raw), 45);
}

#[test]
fn only_an_output_that_is_there_can_be_made_the_default() {
    let make = |id: &str| action_of(&desk(), &Change::Default { id: id.to_owned() });
    assert_eq!(
        make("device-1"),
        Some(Action::Default {
            output: true,
            id: "device-1".to_owned()
        })
    );
    assert_eq!(make("gone"), None, "no longer there");
    assert_eq!(make("device-7"), None, "a microphone is not an output");
    assert_eq!(make(""), None);
}

#[test]
fn with_nothing_in_use_nothing_is_done() {
    let none = snapshot(vec![device(1, true, false, 0x10000, false)]);
    assert_eq!(action_of(&none, &Change::Step { up: true }), None);
    assert_eq!(
        action_of(
            &none,
            &Change::Mute {
                output: true,
                muted: true
            }
        ),
        None
    );
}

fn filtered() -> Snapshot {
    snapshot(vec![
        device(2, true, true, 0x8000, false),
        Device {
            id: "alsa_input.pci.analog".into(),
            ..device(7, false, true, 0x10000, false)
        },
        Device {
            id: "rnnoise_source".into(),
            label: "Noise Canceling source".into(),
            ..device(8, false, false, 0x10000, false)
        },
    ])
}

#[test]
fn the_view_offers_noise_reduction_only_when_the_system_has_a_filter() {
    assert_eq!(view_of(&desk()).unwrap().noise, None);
    let noise = view_of(&filtered()).unwrap().noise.unwrap();
    assert!(!noise.reduced);
    assert_eq!(noise.switch_to, "rnnoise_source");
}

#[test]
fn a_microphone_or_filter_that_is_there_can_be_made_the_one_in_use() {
    let make = |id: &str| action_of(&filtered(), &Change::Input { id: id.to_owned() });
    assert_eq!(
        make("rnnoise_source"),
        Some(Action::Default {
            output: false,
            id: "rnnoise_source".to_owned()
        })
    );
    assert!(make("alsa_input.pci.analog").is_some());
    assert_eq!(make("gone"), None, "no longer there");
    assert_eq!(make("device-2"), None, "an output is not a microphone");
    assert_eq!(make(""), None);
}
