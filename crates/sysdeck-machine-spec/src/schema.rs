//! The closed schema, version 1. Every struct and enum refuses unknown fields and unknown names;
//! there is no free-form map, no `extra` and no raw XML.

use crate::device::{Disk, Network, SharedFolder};
use crate::error::SpecError;
use crate::hostdev::HostDevice;
use crate::ids::MachineUuid;
use crate::limits::MAX_VCPUS;
use crate::name::{CpuModel, MachineName};
use crate::size::{ByteSize, Ranged};
use crate::text::Description;
use serde::{Deserialize, Deserializer};

pub const SCHEMA_VERSION: u32 = 1;

/// `schema = 1`: the only version this crate knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaVersion;

impl<'de> Deserialize<'de> for SchemaVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match u32::deserialize(deserializer) {
            Ok(SCHEMA_VERSION) => Ok(Self),
            _ => Err(serde::de::Error::custom("unknown schema version")),
        }
    }
}

macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($(#[$v:meta])* $variant:ident),+ $(,)? } default $default:ident, $rename:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
        #[serde(rename_all = $rename)]
        pub enum $name { $($(#[$v])* $variant),+ }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }
    };
    ($(#[$doc:meta])* $name:ident { $($(#[$v:meta])* $variant:ident),+ $(,)? } $rename:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
        #[serde(rename_all = $rename)]
        pub enum $name { $($(#[$v])* $variant),+ }
    };
}
pub(crate) use choice;

choice!(
    /// Which libvirt connection the machine belongs to.
    Connection { Session, System } default Session, "lowercase"
);
choice!(MachineType { Q35, Pc } default Q35, "lowercase");
choice!(Template { Windows11, Linux } "lowercase");
choice!(BootDevice { Cdrom, Disk, Network } "lowercase");
choice!(Video { Virtio, Qxl, Vga } default Virtio, "lowercase");
choice!(Sound { Ich9, Ac97 } "lowercase");
choice!(FirmwareKind { Bios, Uefi } default Bios, "lowercase");
choice!(TpmModel { Crb, Tis } "lowercase");
choice!(CpuMode { HostPassthrough, HostModel, Named } "kebab-case");
choice!(GraphicsKind { Spice, Vnc } "lowercase");
choice!(
    /// `socket` is a unix socket; `local` is 127.0.0.1. Nothing wider is in the schema.
    GraphicsListen { Socket, Local } "lowercase"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum TpmVersion {
    #[serde(rename = "1.2")]
    V1_2,
    #[serde(rename = "2.0")]
    V2_0,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tpm {
    pub model: TpmModel,
    pub version: TpmVersion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Firmware {
    #[serde(rename = "type", default)]
    pub kind: FirmwareKind,
    #[serde(default)]
    pub secure_boot: bool,
    pub tpm: Option<Tpm>,
}

pub type Sockets = Ranged<1, 16>;
pub type Cores = Ranged<1, 512>;
pub type Threads = Ranged<1, 8>;
pub type UsbChannels = Ranged<0, 4>;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cpu {
    pub mode: CpuMode,
    pub model: Option<CpuModel>,
    pub sockets: Sockets,
    pub cores: Cores,
    pub threads: Threads,
}

/// All the virtual CPUs of a machine: sockets times cores times threads, at most 4096.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Vcpus(u32);

impl Vcpus {
    pub fn of(cpu: &Cpu) -> Result<Self, SpecError> {
        let total = cpu.sockets.get() * cpu.cores.get() * cpu.threads.get();
        if total > MAX_VCPUS {
            return Err(SpecError::invalid("cpu", "more than 4096 virtual CPUs"));
        }
        Ok(Self(total))
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    pub size: ByteSize,
    #[serde(default)]
    pub balloon: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graphics {
    #[serde(rename = "type")]
    pub kind: GraphicsKind,
    pub listen: GraphicsListen,
    #[serde(default)]
    pub gl: bool,
}

/// Both off unless the profile says so; the clipboard is an explicit bridge, per machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Channels {
    #[serde(default)]
    pub guest_agent: bool,
    #[serde(default)]
    pub clipboard: bool,
}

/// The whole profile. `H` is the host-device type: `HostDevice` for a `Draft`, `Never` for an
/// `Applicable` (see `hostdev`). Only the `HostDevice` form is ever read from a file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "H: Deserialize<'de>"))]
pub struct Profile<H = HostDevice> {
    pub schema: SchemaVersion,
    pub name: MachineName,
    #[serde(default)]
    pub description: Description,
    pub uuid: Option<MachineUuid>,
    #[serde(default)]
    pub connection: Connection,
    #[serde(default)]
    pub machine: MachineType,
    pub template: Option<Template>,
    #[serde(default)]
    pub boot: Vec<BootDevice>,
    #[serde(default)]
    pub autostart: bool,
    #[serde(default)]
    pub video: Video,
    pub sound: Option<Sound>,
    #[serde(default)]
    pub usb_redirect: UsbChannels,
    #[serde(default)]
    pub firmware: Firmware,
    pub cpu: Cpu,
    pub memory: Memory,
    pub graphics: Option<Graphics>,
    #[serde(default)]
    pub channels: Channels,
    #[serde(default)]
    pub disks: Vec<Disk>,
    #[serde(default)]
    pub networks: Vec<Network>,
    #[serde(default)]
    pub shared_folders: Vec<SharedFolder>,
    #[serde(default)]
    pub host_devices: Vec<H>,
}
