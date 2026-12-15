use super::*;

fn input(id: &str, label: &str, default: bool) -> Device {
    Device {
        index: 1,
        id: id.into(),
        label: label.into(),
        output: false,
        volume: vec![0x10000],
        muted: false,
        default,
        port: None,
    }
}

fn output() -> Device {
    Device {
        output: true,
        ..input("alsa_output.pci", "Speakers", true)
    }
}

fn mic(default: bool) -> Device {
    input(
        "alsa_input.pci-0000_00_1f.3.analog-stereo",
        "Built-in microphone",
        default,
    )
}

fn filter(default: bool) -> Device {
    input("rnnoise_source", "Noise Canceling source", default)
}

#[test]
fn with_no_filter_there_is_nothing_to_offer() {
    assert_eq!(of(&[output(), mic(true)]), None);
    assert_eq!(of(&[]), None);
}

#[test]
fn with_only_a_filter_and_no_microphone_there_is_nothing_to_offer() {
    assert_eq!(of(&[output(), filter(true)]), None);
    assert_eq!(of(&[filter(false)]), None);
}

#[test]
fn with_the_microphone_in_use_it_offers_the_filter() {
    let noise = of(&[output(), mic(true), filter(false)]).unwrap();
    assert!(!noise.reduced);
    assert_eq!(noise.switch_to, "rnnoise_source");
}

#[test]
fn with_the_filter_in_use_it_offers_the_microphone() {
    let noise = of(&[output(), mic(false), filter(true)]).unwrap();
    assert!(noise.reduced);
    assert_eq!(noise.switch_to, "alsa_input.pci-0000_00_1f.3.analog-stereo");
}

#[test]
fn a_headset_that_says_it_cancels_noise_is_a_microphone_and_not_a_filter() {
    let headset = input(
        "bluez_input.AA_BB_CC.headset-head-unit",
        "Noise cancelling headset",
        true,
    );
    assert_eq!(of(std::slice::from_ref(&headset)), None);
    let noise = of(&[headset, filter(false)]).unwrap();
    assert!(!noise.reduced);
}

#[test]
fn an_echo_canceller_is_a_filter_too() {
    let echo = input("echo-cancel-source", "Echo-Cancel Source", false);
    assert!(of(&[mic(true), echo]).is_some());
}

#[test]
fn the_outputs_never_count() {
    let sink = Device {
        output: true,
        ..input("noise_sink", "Noise sink", false)
    };
    assert_eq!(of(&[mic(true), sink]), None);
}
