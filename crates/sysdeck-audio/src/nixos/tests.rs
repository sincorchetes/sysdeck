use super::*;
use crate::model::NORM;

fn device(id: &str, output: bool, default: bool) -> Device {
    Device {
        index: 1,
        id: id.into(),
        label: "A device".into(),
        output,
        volume: vec![NORM],
        muted: false,
        default,
        port: None,
    }
}

fn pipewire(devices: Vec<Device>) -> Snapshot {
    Snapshot {
        server: "PulseAudio (on PipeWire 1.6.11)".into(),
        devices,
        ..Snapshot::default()
    }
}

#[test]
fn pipewire_and_its_pulse_layer_are_written() {
    let text = config(&pipewire(vec![]), true).unwrap();
    assert!(text.contains("services.pipewire.enable = true;"));
    assert!(text.contains("services.pipewire.pulse.enable = true;"));
}

#[test]
fn the_default_output_and_input_become_preferences_of_wireplumber() {
    let text = config(
        &pipewire(vec![
            device("alsa_output.pci-0000_01_00.1.hdmi-stereo", true, true),
            device("alsa_input.usb-Mic-00.analog-stereo", false, true),
            device("alsa_output.other", true, false),
        ]),
        true,
    )
    .unwrap();
    let output = text
        .lines()
        .find(|l| l.contains("sysdeck-default-output"))
        .unwrap();
    assert_eq!(
        output,
        "services.pipewire.wireplumber.extraConfig.sysdeck-default-output.\"monitor.alsa.rules\" = \
         [ { matches = [ { \"node.name\" = \"alsa_output.pci-0000_01_00.1.hdmi-stereo\"; } ]; \
         actions = { update-props = { \"priority.session\" = 2000; }; }; } ];"
    );
    assert!(text.contains("sysdeck-default-input"));
    assert!(!text.contains("alsa_output.other"), "only the defaults");
}

#[test]
fn bluetooth_devices_use_the_rules_of_bluez_and_unknown_kinds_are_left_out() {
    let text = config(
        &pipewire(vec![
            device("bluez_output.AA_BB.1", true, true),
            device("weird.virtual", false, true),
        ]),
        true,
    )
    .unwrap();
    assert!(text.contains("\"monitor.bluez.rules\""));
    assert!(!text.contains("weird.virtual") && !text.contains("sysdeck-default-input"));
}

#[test]
fn a_machine_that_is_not_declarative_or_not_on_pipewire_has_nothing_to_show() {
    assert_eq!(config(&pipewire(vec![]), false), None);
    let pulse = Snapshot {
        server: "pulseaudio".into(),
        ..Snapshot::default()
    };
    assert_eq!(config(&pulse, true), None);
}

#[test]
fn a_hostile_device_name_cannot_leave_its_string() {
    let id = "alsa_output.x\"; services.openssh.enable = true; \"";
    let text = config(&pipewire(vec![device(id, true, true)]), true).unwrap();
    assert!(text.contains(r#"alsa_output.x\"; services.openssh.enable = true; \""#));
    assert!(!text.lines().any(|l| l.starts_with("services.openssh")));
}
