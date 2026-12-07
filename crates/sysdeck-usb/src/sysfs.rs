//! Reading `/sys/bus/usb/devices` read-only from the unprivileged TUI.
//!
//! **Documented exception to "everything goes through D-Bus and systemd"** (see AGENTS.md):
//! USBGuard is optional and often disabled on desktop systems, and nothing else on D-Bus lists
//! every plugged USB peripheral with its class, speed and authorization bit. Reading
//! `bus/usb/devices` under `/sys` is read-only, unprivileged, spawns no process and uses no
//! `unsafe`; only regular attribute files are read up to 128 bytes each, and counts are bounded.

use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use crate::model::{MAX_ATTR, MAX_INTERFACES, MAX_USB, UsbClass, UsbDevice, clean, rule::is_hex4};

/// Reads up to [`MAX_USB`] physical USB devices and root hubs from `root/bus/usb/devices`.
pub fn read_usb(root: &Path) -> Vec<UsbDevice> {
    let dir = root.join("bus/usb/devices");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| valid_entry_name(n))
        .collect();
    names.sort();

    let mut devices = Vec::new();
    for name in &names {
        // Interface entries contain `:` (e.g. `1-2:1.0`); only whole devices are top-level rows.
        if name.contains(':') {
            continue;
        }
        if devices.len() >= MAX_USB {
            break;
        }
        if let Some(dev) = read_one(&dir, name, &names) {
            devices.push(dev);
        }
    }
    devices
}

fn read_one(devices_dir: &Path, port: &str, all_names: &[String]) -> Option<UsbDevice> {
    let base = devices_dir.join(port);
    let vendor_id = read_attr(&base, "idVendor")?.to_ascii_lowercase();
    let product_id = read_attr(&base, "idProduct")?.to_ascii_lowercase();
    if !is_hex4(&vendor_id) || !is_hex4(&product_id) {
        return None;
    }
    let vendor = read_attr(&base, "manufacturer").unwrap_or_default();
    let product = read_attr(&base, "product").unwrap_or_default();
    let serial = read_attr(&base, "serial").unwrap_or_default();
    let speed_mbps = read_attr(&base, "speed").unwrap_or_default();
    let authorized = read_attr(&base, "authorized").is_none_or(|v| v != "0");
    let is_root_hub = port.starts_with("usb");

    let mut classes = Vec::new();
    if let Some(dev_cls) = read_attr(&base, "bDeviceClass").and_then(|c| UsbClass::from_hex(&c)) {
        classes.push(dev_cls);
    }
    let prefix = format!("{port}:");
    for iface in all_names
        .iter()
        .filter(|n| n.starts_with(&prefix))
        .take(MAX_INTERFACES)
    {
        if let Some(cls) = read_attr(&devices_dir.join(iface), "bInterfaceClass")
            .and_then(|c| UsbClass::from_hex(&c))
            && !classes.contains(&cls)
        {
            classes.push(cls);
        }
    }
    classes.sort();

    Some(UsbDevice {
        port: port.to_owned(),
        vendor_id,
        product_id,
        vendor,
        product,
        serial,
        speed_mbps,
        authorized,
        is_root_hub,
        classes,
        guard_id: None,
        guard_target: None,
        guard_hash: String::new(),
        guard_rule: None,
    })
}

fn read_attr(dir: &Path, attr: &str) -> Option<String> {
    let file = File::open(dir.join(attr)).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut buf = String::new();
    file.take(MAX_ATTR).read_to_string(&mut buf).ok()?;
    Some(clean(buf.trim()))
}

fn valid_entry_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | ':'))
}

#[cfg(test)]
mod tests;
