//! Domain model for USB peripherals (`/sys/bus/usb/devices` + `org.usbguard1`) and Thunderbolt /
//! USB4 devices (`org.freedesktop.bolt`). External strings and counts are untrusted and bounded.

pub mod rule;

pub const MAX_USB: usize = 128;
pub const MAX_INTERFACES: usize = 32;
pub const MAX_BOLT: usize = 64;
pub const MAX_TEXT: usize = 120;
pub const MAX_RULE: usize = 1024;
pub const MAX_ATTR: u64 = 128;

pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Functional USB device / interface class from the USB-IF specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UsbClass {
    Hid,
    Camera,
    Audio,
    Storage,
    Hub,
    Network,
    Wireless,
    SmartCard,
    Other,
}

impl UsbClass {
    pub fn from_hex(code: &str) -> Option<Self> {
        match u8::from_str_radix(code.trim(), 16).ok()? {
            0x00 => None,
            0x01 => Some(Self::Audio),
            0x02 | 0x0a => Some(Self::Network),
            0x03 => Some(Self::Hid),
            0x08 => Some(Self::Storage),
            0x09 => Some(Self::Hub),
            0x0b => Some(Self::SmartCard),
            0x0e => Some(Self::Camera),
            0xe0 => Some(Self::Wireless),
            _ => Some(Self::Other),
        }
    }

    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Hid => "cls_hid",
            Self::Camera => "cls_camera",
            Self::Audio => "cls_audio",
            Self::Storage => "cls_storage",
            Self::Hub => "cls_hub",
            Self::Network => "cls_network",
            Self::Wireless => "cls_wireless",
            Self::SmartCard => "cls_smartcard",
            Self::Other => "cls_other",
        }
    }
}

/// USBGuard target value (`org.usbguard.Devices1.applyDevicePolicy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardTarget {
    Allow,
    Block,
    Reject,
}

impl GuardTarget {
    pub fn code(self) -> u32 {
        match self {
            Self::Allow => 0,
            Self::Block => 1,
            Self::Reject => 2,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Block => "block",
            Self::Reject => "reject",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsbGuardState {
    #[default]
    Absent,
    /// Present on D-Bus, but listing devices requires polkit authentication.
    Locked,
    Active,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    /// Kernel port name (e.g. `1-2`, `usb1`), or `guard-<id>` when blocked before enumeration.
    pub port: String,
    pub vendor_id: String,
    pub product_id: String,
    pub vendor: String,
    pub product: String,
    pub serial: String,
    pub speed_mbps: String,
    pub authorized: bool,
    pub is_root_hub: bool,
    pub classes: Vec<UsbClass>,
    pub guard_id: Option<u32>,
    pub guard_target: Option<GuardTarget>,
    pub guard_hash: String,
    pub guard_rule: Option<String>,
}

impl UsbDevice {
    pub fn usb_id(&self) -> String {
        if self.vendor_id.is_empty() || self.product_id.is_empty() {
            String::new()
        } else {
            format!("{}:{}", self.vendor_id, self.product_id)
        }
    }

    pub fn display_name(&self) -> String {
        match (self.vendor.trim(), self.product.trim()) {
            ("", "") => self.port.clone(),
            ("", p) => p.to_owned(),
            (v, "") => v.to_owned(),
            (v, p) => format!("{v} {p}"),
        }
    }

    pub fn has_class(&self, cls: UsbClass) -> bool {
        self.classes.contains(&cls)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoltStatus {
    Disconnected,
    Connecting,
    Connected,
    Authorizing,
    AuthError,
    Authorized,
    Unknown,
}

impl BoltStatus {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "disconnected" => Self::Disconnected,
            "connecting" => Self::Connecting,
            "connected" => Self::Connected,
            "authorizing" => Self::Authorizing,
            "auth-error" => Self::AuthError,
            s if s.starts_with("authorized") => Self::Authorized,
            _ => Self::Unknown,
        }
    }

    pub fn is_authorized(self) -> bool {
        self == Self::Authorized
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoltDevice {
    pub object_path: String,
    pub uid: String,
    pub name: String,
    pub vendor: String,
    pub is_host: bool,
    pub status: BoltStatus,
    pub stored: bool,
    pub policy: String,
    pub generation: u32,
}

impl BoltDevice {
    pub fn display_name(&self) -> String {
        match (self.vendor.trim(), self.name.trim()) {
            ("", "") => self.uid.chars().take(8).collect(),
            ("", n) => n.to_owned(),
            (v, "") => v.to_owned(),
            (v, n) => format!("{v} {n}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BoltState {
    #[default]
    Absent,
    Active {
        security_level: String,
        auth_mode: String,
        /// `Some(true)` when all Thunderbolt domains report kernel IOMMU / DMA protection active.
        iommu: Option<bool>,
        devices: Vec<BoltDevice>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub usb: Vec<UsbDevice>,
    pub usbguard: UsbGuardState,
    pub bolt: BoltState,
}

#[cfg(test)]
mod tests;
