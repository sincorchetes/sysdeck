//! Domain model for `org.freedesktop.fwupd`: daemon health, firmware-capable devices, available
//! LVFS upgrades, and configured remotes. All strings and counts are untrusted and bounded.

pub const MAX_DEVICES: usize = 128;
pub const MAX_RELEASES: usize = 16;
pub const MAX_REMOTES: usize = 32;
pub const MAX_TEXT: usize = 120;
pub const MAX_SUMMARY: usize = 240;

pub const FLAG_INTERNAL: u64 = 1 << 0;
pub const FLAG_UPDATABLE: u64 = 1 << 1;
pub const FLAG_REQUIRE_AC: u64 = 1 << 3;
pub const FLAG_LOCKED: u64 = 1 << 4;
pub const FLAG_NEEDS_REBOOT: u64 = 1 << 8;
pub const FLAG_NEEDS_SHUTDOWN: u64 = 1 << 17;
pub const FLAG_NEEDS_ACTIVATION: u64 = 1 << 23;
pub const FLAG_SIGNED_PAYLOAD: u64 = 1 << 27;

/// `libfwupd` sentinel when the machine has no battery or its level is unknown.
pub const BATTERY_INVALID: u32 = 101;
/// `FwupdRemoteKind::DOWNLOAD` (remote HTTPS LVFS repository).
pub const REMOTE_KIND_DOWNLOAD: u32 = 2;

pub fn clean(text: &str) -> String {
    clean_bounded(text, MAX_TEXT)
}

pub fn clean_bounded(text: &str, max: usize) -> String {
    text.chars()
        .take(max)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonInfo {
    pub version: String,
    pub only_trusted: bool,
    pub tainted: bool,
    pub status: u32,
    pub percentage: u32,
    pub battery_level: u32,
    pub battery_threshold: u32,
    pub on_battery: bool,
}

impl Default for DaemonInfo {
    fn default() -> Self {
        Self {
            version: String::new(),
            only_trusted: true,
            tainted: false,
            status: 1,
            percentage: 0,
            battery_level: BATTERY_INVALID,
            battery_threshold: 0,
            on_battery: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub summary: String,
    pub remote_id: String,
    pub download_uri: String,
    pub size: u64,
    pub urgency: u32,
    pub trusted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareDevice {
    pub device_id: String,
    pub name: String,
    pub vendor: String,
    pub summary: String,
    pub plugin: String,
    pub version: String,
    pub bootloader_version: String,
    pub lowest_version: String,
    pub flags: u64,
    pub update_error: String,
    pub upgrades: Vec<Release>,
}

impl FirmwareDevice {
    pub fn display_name(&self) -> String {
        match (self.vendor.trim(), self.name.trim()) {
            ("", "") => self.device_id.chars().take(12).collect(),
            ("", n) => n.to_owned(),
            (v, "") => v.to_owned(),
            (v, n) if n.starts_with(v) => n.to_owned(),
            (v, n) => format!("{v} {n}"),
        }
    }

    pub fn short_id(&self) -> String {
        self.device_id.chars().take(8).collect()
    }

    pub fn is_internal(&self) -> bool {
        self.flags & FLAG_INTERNAL != 0
    }

    pub fn is_updatable(&self) -> bool {
        self.flags & FLAG_UPDATABLE != 0
    }

    pub fn requires_ac(&self) -> bool {
        self.flags & FLAG_REQUIRE_AC != 0
    }

    pub fn is_locked(&self) -> bool {
        self.flags & FLAG_LOCKED != 0
    }

    pub fn needs_reboot(&self) -> bool {
        self.flags & FLAG_NEEDS_REBOOT != 0
    }

    pub fn needs_shutdown(&self) -> bool {
        self.flags & FLAG_NEEDS_SHUTDOWN != 0
    }

    pub fn needs_activation(&self) -> bool {
        self.flags & FLAG_NEEDS_ACTIVATION != 0
    }

    pub fn signed_payload(&self) -> bool {
        self.flags & FLAG_SIGNED_PAYLOAD != 0
    }

    pub fn latest_upgrade(&self) -> Option<&Release> {
        self.upgrades.first()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub id: String,
    pub title: String,
    pub kind: u32,
    pub enabled: bool,
    pub metadata_uri: String,
    pub signature_uri: String,
    pub updated_epoch: Option<u64>,
}

impl Remote {
    pub fn can_refresh(&self) -> bool {
        self.enabled && self.kind == REMOTE_KIND_DOWNLOAD && !self.metadata_uri.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub daemon: DaemonInfo,
    pub devices: Vec<FirmwareDevice>,
    pub remotes: Vec<Remote>,
}

impl Snapshot {
    pub fn device(&self, id: &str) -> Option<&FirmwareDevice> {
        self.devices.iter().find(|d| d.device_id == id)
    }
}

#[cfg(test)]
mod tests;
