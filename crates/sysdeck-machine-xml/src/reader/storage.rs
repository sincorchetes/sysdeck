//! Disks, network cards and shared folders of a domain.

use crate::tree::Node;
use sysdeck_machine_spec::{
    CacheMode, Discard, Disk, DiskBus, DiskId, DiskSource, FileSource, HostPath, InterfaceName,
    Mac, MacSetting, NetKind, Network, NetworkName, NicModel, PoolName, ShareTag, SharedFolder,
    VolumeName, VolumeRef,
};

fn driver_attr(node: &mut Node, name: &str) -> Option<String> {
    node.children
        .iter_mut()
        .find(|c| c.name == "driver")
        .and_then(|d| d.take_attr(name))
}

pub fn disk(n: &mut Node) -> Option<Disk> {
    let kind = n.take_attr("type")?;
    let cdrom = match n.take_attr("device").as_deref() {
        Some("cdrom") => true,
        Some("disk") | None => false,
        _ => return None,
    };
    let source = n.take_child("source")?;
    let (source, name) = match kind.as_str() {
        "file" => {
            let path = HostPath::new(&source.take_attr("file")?).ok()?;
            let name = path.as_str().to_owned();
            (DiskSource::File(FileSource { path }), name)
        }
        "volume" => {
            let pool = PoolName::new(&source.take_attr("pool")?).ok()?;
            let volume = source.take_attr("volume")?;
            let name = VolumeName::new(&volume).ok()?;
            (DiskSource::Volume(VolumeRef { pool, name }), volume)
        }
        _ => return None,
    };
    let derived = if name.ends_with(".qcow2") {
        "qcow2"
    } else {
        "raw"
    };
    n.children
        .iter_mut()
        .find(|c| c.name == "driver")?
        .take_attr("name");
    driver_attr_if(n, "type", derived)?;
    let cache = match driver_attr(n, "cache").as_deref() {
        None | Some("none") => CacheMode::None,
        Some("writethrough") => CacheMode::Writethrough,
        Some("writeback") => CacheMode::Writeback,
        Some("directsync") => CacheMode::Directsync,
        Some("unsafe") => CacheMode::Unsafe,
        _ => return None,
    };
    let discard = match driver_attr(n, "discard").as_deref() {
        None => None,
        Some("unmap") => Some(Discard::Unmap),
        Some("ignore") => Some(Discard::Ignore),
        _ => return None,
    };
    n.take_child("driver");
    let target = n.take_child("target")?;
    let bus = match target.take_attr("bus")?.as_str() {
        "virtio" => DiskBus::Virtio,
        "sata" => DiskBus::Sata,
        "scsi" => DiskBus::Scsi,
        _ => return None,
    };
    let id = DiskId::new(&target.take_attr("dev")?).ok()?;
    if cdrom {
        n.take_child("readonly")?;
    }
    Some(Disk {
        id,
        cdrom,
        bus,
        cache,
        discard,
        source,
        sha256: None,
    })
}

/// Takes the `type` of the driver only when it is the one the writer would derive.
fn driver_attr_if(node: &mut Node, name: &str, expected: &str) -> Option<()> {
    let driver = node.children.iter_mut().find(|c| c.name == "driver")?;
    (driver.attr(name) == Some(expected)).then(|| driver.take_attr(name))?;
    Some(())
}

pub fn interface(n: &mut Node) -> Option<Network> {
    let kind = n.take_attr("type")?;
    let mac = match n.take_child("mac") {
        Some(mac) => MacSetting::Fixed(Mac::parse(&mac.take_attr("address")?).ok()?),
        None => MacSetting::Auto,
    };
    let source = n.take_child("source")?;
    let (kind, network, device) = match kind.as_str() {
        "network" => (
            NetKind::Nat,
            Some(NetworkName::new(&source.take_attr("network")?).ok()?),
            None,
        ),
        "bridge" => (
            NetKind::Bridge,
            None,
            Some(InterfaceName::new(&source.take_attr("bridge")?).ok()?),
        ),
        "direct" => {
            (source.take_attr("mode").as_deref() == Some("bridge")).then_some(())?;
            (
                NetKind::Macvtap,
                None,
                Some(InterfaceName::new(&source.take_attr("dev")?).ok()?),
            )
        }
        _ => return None,
    };
    let model = match n.take_child("model") {
        None => NicModel::Virtio,
        Some(m) => match m.take_attr("type")?.as_str() {
            "virtio" => NicModel::Virtio,
            "e1000e" => NicModel::E1000e,
            "rtl8139" => NicModel::Rtl8139,
            _ => return None,
        },
    };
    Some(Network {
        kind,
        network,
        device,
        model,
        mac,
    })
}

pub fn filesystem(n: &mut Node) -> Option<SharedFolder> {
    (n.take_attr("type")? == "mount").then_some(())?;
    n.take_attr("accessmode");
    (n.take_child("driver")?.take_attr("type")? == "virtiofs").then_some(())?;
    let host_path = HostPath::new(&n.take_child("source")?.take_attr("dir")?).ok()?;
    let tag = ShareTag::new(&n.take_child("target")?.take_attr("dir")?).ok()?;
    Some(SharedFolder {
        tag,
        host_path,
        read_only: n.take_child("readonly").is_some(),
    })
}
