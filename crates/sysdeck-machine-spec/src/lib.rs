//! The closed, typed TOML profile of a virtual machine (`docs/design/machines.md`).
//!
//! No D-Bus, no XML, no graphics, no filesystem. A profile is an untrusted download: `load`
//! bounds it, parses it into a schema that refuses whatever it does not name, cross-checks it
//! and gives a `Draft` (for the review screen) or, only when it has no host device, an
//! `Applicable` (the only thing a backend or the XML writer accepts).

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod check;
mod danger;
mod device;
mod error;
mod hostdev;
mod ids;
pub mod limits;
mod media;
mod name;
mod parse;
mod path;
mod schema;
mod size;
mod state;
mod text;

pub use check::check;
pub use device::{
    CacheMode, Discard, Disk, DiskBus, DiskSource, FileSource, ImageFormat, NetKind, Network,
    NewVolume, NicModel, SharedFolder, VolumeRef,
};
pub use error::{PathRefusal, SpecError};
pub use hostdev::{
    AppliedHostDevice, HOST_DEVICES_ENABLED, HoldsDevices, HostDevice, HostDeviceKind, Never,
};
pub use ids::{Mac, MacSetting, MachineUuid, PciAddress, Sha256Hex, UsbId};
pub use media::{InstallMedia, UserConfirmed, Verified};
pub use name::{
    CpuModel, DiskId, InterfaceName, MachineName, NetworkName, PoolName, ShareTag, VolumeName,
};
pub use parse::{bounded_text, parse, read_bounded};
pub use path::{AllowList, HostPath, check_share_source};
pub use schema::{
    BootDevice, Channels, Connection, Cores, Cpu, CpuMode, Firmware, FirmwareKind, Graphics,
    GraphicsKind, GraphicsListen, MachineType, Memory, Profile, SCHEMA_VERSION, SchemaVersion,
    Sockets, Sound, Template, Threads, Tpm, TpmModel, TpmVersion, UsbChannels, Vcpus, Video,
};
pub use size::{ByteSize, Ranged};
pub use state::{Applicable, Draft, Finding, HostContext, Level, Loaded};
pub use text::{Description, Origin};

/// A profile file: bound, parse, cross-check. Always the same path, whether the bytes came from
/// an import or from `~/.config/sysdeck/machines`.
pub fn load(bytes: &[u8], host: &HostContext) -> Result<Loaded, SpecError> {
    check(parse(bytes)?, host).map(Loaded::of)
}
