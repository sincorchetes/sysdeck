//! What the panel shows, as the lines of a NixOS configuration: PipeWire with its PulseAudio
//! layer, and the output and input that are the default as a preference for WirePlumber. sysdeck
//! writes none of it; the user reads it and copies it where their configuration is.
//!
//! Volumes and mute are left out on purpose: NixOS has no option for them, and WirePlumber keeps
//! them by itself between sessions.

use sysdeck_core::nix::{Config, Value};

use crate::model::{Device, Snapshot};

/// How much more than the others a default device is wanted: the devices of a machine have
/// priorities of a few hundred to a thousand.
const PRIORITY: i64 = 2000;

/// The configuration for what was read, or `None` on a machine that is not declarative or whose
/// server is not PipeWire (a PulseAudio server is set up with other options).
pub fn config(snapshot: &Snapshot, declarative: bool) -> Option<String> {
    if !declarative || !snapshot.server.contains("PipeWire") {
        return None;
    }
    let mut config = Config::default();
    config.comment("What the sound server runs now, from the Audio panel.");
    config.set("services.pipewire.enable", Value::Bool(true));
    config.set("services.pipewire.pulse.enable", Value::Bool(true));
    for device in snapshot.devices.iter().filter(|d| d.default) {
        prefer(&mut config, device);
    }
    Some(config.render())
}

/// A rule that makes WirePlumber choose `device` before the others, which is how a default is
/// kept on NixOS. Only devices of the two kinds WirePlumber has rules for (ALSA and Bluetooth)
/// are written; the name of the device says which.
fn prefer(config: &mut Config, device: &Device) {
    let Some(rules) = ["alsa", "bluez"]
        .into_iter()
        .find(|bus| device.id.starts_with(&format!("{bus}_")))
        .map(|bus| format!("monitor.{bus}.rules"))
    else {
        return;
    };
    let name = if device.output {
        "sysdeck-default-output"
    } else {
        "sysdeck-default-input"
    };
    let rule = Value::Attrs(vec![
        (
            "matches".into(),
            Value::List(vec![Value::Attrs(vec![(
                "node.name".into(),
                Value::Text(device.id.clone()),
            )])]),
        ),
        (
            "actions".into(),
            Value::Attrs(vec![(
                "update-props".into(),
                Value::Attrs(vec![("priority.session".into(), Value::Int(PRIORITY))]),
            )]),
        ),
    ]);
    config.set_in(
        &[
            "services",
            "pipewire",
            "wireplumber",
            "extraConfig",
            name,
            &rules,
        ],
        Value::List(vec![rule]),
    );
}

#[cfg(test)]
mod tests;
