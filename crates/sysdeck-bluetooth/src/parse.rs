//! Turns what BlueZ answers to `GetManagedObjects` into the panel's own model.
//!
//! Everything in the answer is untrusted: the devices choose their names, and a place
//! full of them can send more than the panel can show. So names are cleaned, the number
//! of devices is bounded, and a property of the wrong type is left out, never a panic.

use std::collections::HashMap;

use zbus::{OwnedObjectPath, OwnedVariant};

use crate::model::{self, Adapter, Device, MAX_DEVICES, Snapshot, clean_name};

pub type Properties = HashMap<String, OwnedVariant>;
pub type Interfaces = HashMap<String, Properties>;
pub type Objects = HashMap<OwnedObjectPath, Interfaces>;

const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const NETWORK: &str = "org.bluez.Network1";

fn text<'a>(properties: &'a Properties, name: &str) -> Option<&'a str> {
    properties.get(name)?.downcast_ref::<&str>().ok()
}

fn flag(properties: &Properties, name: &str) -> bool {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

/// The adapter and the devices that belong to it.
pub fn snapshot(objects: &Objects) -> Snapshot {
    let Some((path, properties)) = first_adapter(objects) else {
        return Snapshot::default();
    };
    let adapter = adapter(path, properties);
    let prefix = format!("{path}/");
    let mut devices: Vec<Device> = objects
        .iter()
        .filter(|(device_path, _)| device_path.as_str().starts_with(&prefix))
        .filter_map(|(device_path, interfaces)| device(device_path.as_str(), interfaces))
        .collect();
    model::sort(&mut devices);
    devices.truncate(MAX_DEVICES);
    Snapshot {
        adapter: Some(adapter),
        devices,
    }
}

/// The adapter whose path sorts first, so the choice does not change between readings.
fn first_adapter(objects: &Objects) -> Option<(&str, &Properties)> {
    objects
        .iter()
        .filter_map(|(path, interfaces)| Some((path.as_str(), interfaces.get(ADAPTER)?)))
        .min_by_key(|(path, _)| *path)
}

fn adapter(path: &str, properties: &Properties) -> Adapter {
    let alias = text(properties, "Alias").or_else(|| text(properties, "Name"));
    Adapter {
        path: path.to_owned(),
        alias: clean_name(alias.unwrap_or("Bluetooth")),
        address: clean_name(text(properties, "Address").unwrap_or("")),
        powered: flag(properties, "Powered"),
        discovering: flag(properties, "Discovering"),
        sharing: false,
        discoverable: flag(properties, "Discoverable"),
    }
}

fn device(path: &str, interfaces: &Interfaces) -> Option<Device> {
    let properties = interfaces.get(DEVICE)?;
    let address = text(properties, "Address").unwrap_or("");
    let alias = text(properties, "Alias")
        .or_else(|| text(properties, "Name"))
        .unwrap_or(address);
    Some(Device {
        path: path.to_owned(),
        address: clean_name(address),
        alias: clean_name(alias),
        paired: flag(properties, "Paired"),
        connected: flag(properties, "Connected"),
        trusted: flag(properties, "Trusted"),
        rssi: properties
            .get("RSSI")
            .and_then(|v| v.downcast_ref::<i16>().ok()),
        battery: interfaces
            .get(BATTERY)
            .and_then(|b| b.get("Percentage"))
            .and_then(|v| v.downcast_ref::<u8>().ok())
            .map(|percent| percent.min(100)),
        network: interfaces.get(NETWORK).map(|n| flag(n, "Connected")),
    })
}

#[cfg(test)]
mod network_tests;
#[cfg(test)]
mod tests;
