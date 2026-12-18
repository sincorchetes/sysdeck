//! The dangerous options of a profile and how much the user is asked
//! (`docs/design/machines.md`, "Dangerous options and how they are treated").
//!
//! What the record puts at level R is not here: it cannot be said in the schema at all, or it is
//! an error of the checks (a path outside the allowed folders).

use crate::device::{CacheMode, NetKind};
use crate::hostdev::{HostDevice, HostDeviceKind};
use crate::schema::{Connection, Profile, Vcpus};
use crate::state::{Finding, HostContext, Level};

fn finding(level: Level, code: &'static str) -> Finding {
    Finding {
        level,
        code,
        subject: None,
    }
}

fn about(level: Level, code: &'static str, subject: &str) -> Finding {
    Finding {
        level,
        code,
        subject: Some(subject.to_owned()),
    }
}

pub(crate) fn findings(
    profile: &Profile<HostDevice>,
    host: &HostContext,
    vcpus: Vcpus,
) -> Vec<Finding> {
    let mut out = Vec::new();
    if profile.connection == Connection::System {
        out.push(finding(Level::Warn, "system_connection"));
    }
    if profile.autostart {
        out.push(finding(Level::Warn, "autostart"));
    }
    if profile.usb_redirect.get() > 0 {
        out.push(finding(Level::Warn, "usb_redirect"));
    }
    if profile.firmware.tpm.is_some() {
        out.push(finding(Level::Warn, "tpm_needs_swtpm"));
    }
    if vcpus.get() > host.cpus {
        out.push(finding(Level::Warn, "vcpus_over_host"));
    }
    if profile.memory.size > host.mem_total {
        out.push(finding(Level::Warn, "memory_over_host"));
    }
    out.extend(disk_findings(profile));
    out.extend(network_and_share_findings(profile));
    out.extend(host_device_findings(profile));
    out
}

fn disk_findings(profile: &Profile<HostDevice>) -> Vec<Finding> {
    let mut out = Vec::new();
    for disk in &profile.disks {
        let id = disk.id.as_str();
        match disk.cache {
            CacheMode::Unsafe => out.push(about(Level::Confirm, "cache_unsafe", id)),
            CacheMode::Writeback => out.push(about(Level::Warn, "cache_writeback", id)),
            _ => {}
        }
        if disk.cdrom && disk.sha256.is_none() {
            out.push(about(Level::Warn, "media_without_hash", id));
        }
    }
    out
}

fn network_and_share_findings(profile: &Profile<HostDevice>) -> Vec<Finding> {
    let mut out = Vec::new();
    for (index, card) in profile.networks.iter().enumerate() {
        if card.kind != NetKind::Nat {
            out.push(about(
                Level::Confirm,
                "network_on_host_lan",
                &index.to_string(),
            ));
        }
    }
    for share in &profile.shared_folders {
        let code = if share.read_only {
            "shared_folder"
        } else {
            "shared_folder_writable"
        };
        out.push(about(Level::Confirm, code, share.tag.as_str()));
    }
    out
}

fn host_device_findings(profile: &Profile<HostDevice>) -> Vec<Finding> {
    if profile.host_devices.is_empty() {
        return Vec::new();
    }
    let mut out = vec![finding(Level::Warn, "host_devices_cannot_be_applied_yet")];
    let mut has_pci = false;
    for device in &profile.host_devices {
        match device.kind() {
            Ok(HostDeviceKind::Pci) => {
                has_pci = true;
                out.push(finding(Level::ConfirmPlus, "host_pci"));
            }
            _ => out.push(finding(Level::Confirm, "host_usb")),
        }
    }
    if has_pci && profile.autostart {
        out.push(finding(Level::ConfirmPlus, "autostart_with_passthrough"));
    }
    if profile.channels.clipboard {
        out.push(finding(Level::Confirm, "clipboard_with_passthrough"));
    }
    out
}
