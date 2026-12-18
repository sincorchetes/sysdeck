//! Disks, network cards and shared folders of a profile.

use crate::ids::{MacSetting, Sha256Hex};
use crate::name::{DiskId, InterfaceName, NetworkName, PoolName, ShareTag, VolumeName};
use crate::path::HostPath;
use crate::schema::choice;
use crate::size::ByteSize;
use serde::Deserialize;

choice!(DiskBus { Virtio, Sata, Scsi, Nvme } "lowercase");
choice!(
    /// `unsafe` and `writeback` are dangerous (`danger`).
    CacheMode { None, Writethrough, Writeback, Directsync, Unsafe } default None, "lowercase"
);
choice!(Discard { Ignore, Unmap } "lowercase");
choice!(ImageFormat { Qcow2, Raw } "lowercase");
choice!(NetKind { Nat, Bridge, Macvtap } "lowercase");
choice!(NicModel { Virtio, E1000e, Rtl8139 } default Virtio, "lowercase");

/// A new volume that libvirt makes in a pool (never `qemu-img`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewVolume {
    pub pool: PoolName,
    pub format: ImageFormat,
    pub size: ByteSize,
}

/// A volume that a pool already lists: no path at all, libvirt resolves it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolumeRef {
    pub pool: PoolName,
    pub name: VolumeName,
}

/// A file by path: only inside the allowed folders (`path`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileSource {
    pub path: HostPath,
}

/// `{ new = {...} }`, `{ volume = {...} }` or `{ file = {...} }`: one key, nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiskSource {
    New(NewVolume),
    Volume(VolumeRef),
    File(FileSource),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disk {
    pub id: DiskId,
    #[serde(default)]
    pub cdrom: bool,
    pub bus: DiskBus,
    #[serde(default)]
    pub cache: CacheMode,
    pub discard: Option<Discard>,
    pub source: DiskSource,
    /// The SHA-256 of an installation image, from the vendor's page.
    pub sha256: Option<Sha256Hex>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    #[serde(rename = "type")]
    pub kind: NetKind,
    /// The libvirt network a `nat` card joins.
    pub network: Option<NetworkName>,
    /// The host bridge or parent interface of a `bridge` or `macvtap` card.
    pub device: Option<InterfaceName>,
    #[serde(default)]
    pub model: NicModel,
    #[serde(default)]
    pub mac: MacSetting,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedFolder {
    pub tag: ShareTag,
    pub host_path: HostPath,
    #[serde(default = "read_only_by_default")]
    pub read_only: bool,
}

const fn read_only_by_default() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_disk(text: &str) -> Result<Disk, toml::de::Error> {
        toml::from_str(text)
    }

    #[test]
    fn a_disk_source_is_exactly_one_known_kind() {
        let base = "id = \"a\"\nbus = \"virtio\"\n";
        let ok = |src: &str| parse_disk(&format!("{base}source = {src}"));
        assert!(ok("{ new = { pool = \"p\", format = \"qcow2\", size = \"1GiB\" } }").is_ok());
        assert!(ok("{ volume = { pool = \"p\", name = \"a.iso\" } }").is_ok());
        assert!(ok("{ file = { path = \"/srv/a.iso\" } }").is_ok());
        assert!(ok("{ block = { path = \"/dev/sda\" } }").is_err());
        assert!(
            ok("{ volume = { pool = \"p\", name = \"a\" }, file = { path = \"/a/b\" } }").is_err()
        );
        assert!(ok("{ volume = { pool = \"p\", name = \"a\", path = \"/dev/sda\" } }").is_err());
        assert!(ok("\"/dev/sda\"").is_err());
    }

    #[test]
    fn defaults_are_the_safe_ones() {
        let disk =
            parse_disk("id = \"a\"\nbus = \"sata\"\nsource = { file = { path = \"/s/a\" } }")
                .unwrap();
        assert_eq!(
            (disk.cdrom, disk.cache, disk.discard, disk.sha256),
            (false, CacheMode::None, None, None)
        );
        let share: SharedFolder = toml::from_str("tag = \"t\"\nhost_path = \"~/x\"").unwrap();
        assert!(share.read_only);
        let nic: Network = toml::from_str("type = \"nat\"\nnetwork = \"default\"").unwrap();
        assert_eq!((nic.model, nic.mac), (NicModel::Virtio, MacSetting::Auto));
    }

    #[test]
    fn unknown_fields_are_refused_in_every_struct() {
        assert!(
            parse_disk(
                "id = \"a\"\nbus = \"sata\"\nsource = { file = { path = \"/s/a\" } }\nx = 1"
            )
            .is_err()
        );
        assert!(toml::from_str::<Network>("type = \"nat\"\nscript = \"/bin/sh\"").is_err());
        assert!(
            toml::from_str::<SharedFolder>("tag = \"t\"\nhost_path = \"~/x\"\nexec = true")
                .is_err()
        );
    }
}
