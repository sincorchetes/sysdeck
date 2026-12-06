//! What the panel shows, as the lines of a NixOS configuration: BlueZ, and whether the adapter
//! is powered when the machine starts. sysdeck writes none of it; the user reads it and copies
//! it where their configuration is.
//!
//! Paired and trusted devices are not written: BlueZ keeps them in `/var/lib/bluetooth`, and
//! the configuration has no place for them.

use sysdeck_core::nix::{Config, Value};

use crate::model::Snapshot;

/// The configuration for what was read, or `None` on a machine that is not declarative or has
/// no adapter.
pub fn config(snapshot: &Snapshot, declarative: bool) -> Option<String> {
    let adapter = snapshot.adapter.as_ref().filter(|_| declarative)?;
    let mut config = Config::default();
    config.comment("What BlueZ has now, from the Bluetooth panel.");
    config.set("hardware.bluetooth.enable", Value::Bool(true));
    config.set(
        "hardware.bluetooth.powerOnBoot",
        Value::Bool(adapter.powered),
    );
    if snapshot.devices.iter().any(|d| d.paired) {
        config.comment("Paired devices are kept by BlueZ in /var/lib/bluetooth, not here.");
    }
    Some(config.render())
}

#[cfg(test)]
mod tests;
