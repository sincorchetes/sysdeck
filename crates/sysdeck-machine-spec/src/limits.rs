//! Every bound of the profile, in one place (docs/design/machines.md, "The TOML profile").

/// The file, read through a bounded reader before anything is parsed.
pub const MAX_PROFILE_BYTES: usize = 256 * 1024;
/// Nesting of tables and arrays after parsing.
pub const MAX_DEPTH: usize = 8;
pub const MAX_DISKS: usize = 32;
pub const MAX_NETWORKS: usize = 16;
pub const MAX_HOST_DEVICES: usize = 16;
pub const MAX_SHARED_FOLDERS: usize = 16;
/// Other functions of the IOMMU group listed beside one PCI device.
pub const MAX_ALSO: usize = 8;
pub const MAX_BOOT: usize = 3;
pub const MAX_NAME: usize = 64;
pub const MAX_DESCRIPTION: usize = 1024;
pub const MAX_ORIGIN: usize = 256;
pub const MAX_PATH: usize = 4096;
pub const MAX_PATH_COMPONENT: usize = 255;
/// All the virtual CPUs of a machine (sockets times cores times threads).
pub const MAX_VCPUS: u32 = 4096;
/// A size of anything: one pebibyte.
pub const MAX_BYTES: u64 = 1 << 50;
pub const MIN_MEMORY: u64 = 16 << 20;
pub const MAX_MEMORY: u64 = 4 << 40;
pub const MIN_DISK: u64 = 1 << 20;
/// An error message built from the parser's: cut here.
pub const MAX_MESSAGE: usize = 200;
