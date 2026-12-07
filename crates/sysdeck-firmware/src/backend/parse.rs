//! Safe bounded decoding of `org.freedesktop.fwupd` D-Bus dictionaries (`a{sv}` / `aa{sv}`).

use std::collections::HashMap;

use zbus::OwnedVariant;

use crate::{
    model::{
        BATTERY_INVALID, DaemonInfo, FirmwareDevice, MAX_DEVICES, MAX_RELEASES, MAX_REMOTES,
        MAX_SUMMARY, Release, Remote, clean, clean_bounded,
    },
    safety::valid_fwupd_id,
};

pub type Dict = HashMap<String, OwnedVariant>;

pub fn parse_daemon(props: &Dict, on_battery: bool) -> DaemonInfo {
    DaemonInfo {
        version: clean(&str_val(props, "DaemonVersion")),
        only_trusted: bool_opt(props, "OnlyTrusted").unwrap_or(true),
        tainted: bool_opt(props, "Tainted").unwrap_or(false),
        status: u32_opt(props, "Status").unwrap_or(1),
        percentage: u32_opt(props, "Percentage").unwrap_or(0).min(100),
        battery_level: u32_opt(props, "BatteryLevel").unwrap_or(BATTERY_INVALID),
        battery_threshold: u32_opt(props, "BatteryThreshold").unwrap_or(0),
        on_battery,
    }
}

pub fn parse_devices(raw: Vec<Dict>) -> Vec<FirmwareDevice> {
    let mut out: Vec<FirmwareDevice> = raw
        .into_iter()
        .filter_map(|d| parse_one_device(&d))
        .take(MAX_DEVICES)
        .collect();
    out.sort_by(|a, b| {
        b.is_updatable()
            .cmp(&a.is_updatable())
            .then_with(|| a.display_name().cmp(&b.display_name()))
            .then_with(|| a.device_id.cmp(&b.device_id))
    });
    out
}

fn parse_one_device(d: &Dict) -> Option<FirmwareDevice> {
    let device_id = str_val(d, "DeviceId");
    if !valid_fwupd_id(&device_id) {
        return None;
    }
    Some(FirmwareDevice {
        device_id,
        name: clean(&str_val(d, "Name")),
        vendor: clean(&str_val(d, "Vendor")),
        summary: clean_bounded(&str_val(d, "Summary"), MAX_SUMMARY),
        plugin: clean(&str_val(d, "Plugin")),
        version: clean(&str_val(d, "Version")),
        bootloader_version: clean(&str_val(d, "VersionBootloader")),
        lowest_version: clean(&str_val(d, "VersionLowest")),
        flags: u64_opt(d, "Flags").unwrap_or(0),
        update_error: clean_bounded(&str_val(d, "UpdateError"), MAX_SUMMARY),
        upgrades: Vec::new(),
    })
}

pub fn parse_releases(raw: Vec<Dict>) -> Vec<Release> {
    raw.into_iter()
        .take(MAX_RELEASES)
        .filter_map(|r| {
            let version = clean(&str_val(&r, "Version"));
            if version.is_empty() {
                return None;
            }
            let locs = str_list(&r, "Locations");
            let uri = locs
                .into_iter()
                .next()
                .unwrap_or_else(|| str_val(&r, "Uri"));
            let trust = u64_opt(&r, "TrustFlags").unwrap_or(0);
            Some(Release {
                version,
                summary: clean_bounded(&str_val(&r, "Summary"), MAX_SUMMARY),
                remote_id: clean(&str_val(&r, "RemoteId")),
                download_uri: clean_bounded(&uri, 512),
                size: u64_opt(&r, "Size").unwrap_or(0),
                urgency: u32_opt(&r, "Urgency").unwrap_or(0),
                trusted: trust != 0,
            })
        })
        .collect()
}

pub fn parse_remotes(raw: Vec<Dict>) -> Vec<Remote> {
    raw.into_iter()
        .take(MAX_REMOTES)
        .filter_map(|r| {
            let mut id = str_val(&r, "RemoteId");
            if id.is_empty() {
                id = str_val(&r, "Id");
            }
            if !valid_fwupd_id(&id) {
                return None;
            }
            let kind = u32_opt(&r, "Kind")
                .or_else(|| u32_opt(&r, "Type"))
                .unwrap_or(0);
            let meta = clean_bounded(&str_val(&r, "MetadataUri"), 512);
            let mut sig = clean_bounded(&str_val(&r, "MetadataUriSig"), 512);
            if sig.is_empty() && !meta.is_empty() {
                sig = format!("{meta}.jcat");
            }
            Some(Remote {
                id,
                title: clean(&str_val(&r, "Title")),
                kind,
                enabled: bool_opt(&r, "Enabled").unwrap_or(false),
                metadata_uri: meta,
                signature_uri: sig,
                updated_epoch: u64_opt(&r, "ModificationTime").filter(|t| *t > 0),
            })
        })
        .collect()
}

fn str_val(d: &Dict, k: &str) -> String {
    d.get(k)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .unwrap_or("")
        .to_owned()
}

fn bool_opt(d: &Dict, k: &str) -> Option<bool> {
    d.get(k).and_then(|v| v.downcast_ref::<bool>().ok())
}

fn u32_opt(d: &Dict, k: &str) -> Option<u32> {
    d.get(k).and_then(|v| v.downcast_ref::<u32>().ok())
}

fn u64_opt(d: &Dict, k: &str) -> Option<u64> {
    d.get(k).and_then(|v| v.downcast_ref::<u64>().ok())
}

fn str_list(d: &Dict, k: &str) -> Vec<String> {
    let Some(v) = d.get(k) else {
        return Vec::new();
    };
    Vec::<String>::try_from(v.clone()).unwrap_or_default()
}
