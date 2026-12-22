//! Every disk of a domain, for deciding what a snapshot of a volume covers (`docs/design/backups.md`,
//! "Libvirt guest freeze"). It is **not** `read_domain`: that one maps only the disks that the schema
//! of a profile can hold (a file or a volume of a pool) and leaves the rest as "unmapped", which for a
//! backup would be a disk lost without a word. Here **every `<disk>` of `<devices>` gives one entry**,
//! in the order of the document; what cannot be placed is `Other`, never left out.
//!
//! The backing files of an image (`<backingStore>`) are not looked at: they are read, not written.

use crate::error::XmlError;
use crate::limits::MAX_GUEST_DISKS;
use crate::tree::{Node, parse};
use sysdeck_machine_spec::{HostPath, PoolName, VolumeName};

/// Where the data of a disk lives, as far as the XML says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestDiskSource {
    /// An image in a file of the host (`type='file'`).
    File(HostPath),
    /// A device of the host (`type='block'`, and a `lun` passthrough), as `/dev/vg/lv`.
    Block(HostPath),
    /// A volume of a storage pool of libvirt: the XML does not say where the pool is.
    PoolVolume { pool: PoolName, name: VolumeName },
    /// A disk that is served over the network (`type='network'`): not on a volume of this host.
    Network,
    /// Anything else, or a source that is missing or that is not a path we can use. **Never** assumed
    /// to be outside the volumes of a run.
    Other,
}

/// One `<disk>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestDisk {
    pub source: GuestDiskSource,
    /// Can the guest write to it? False only for a CD-ROM or a disk marked `<readonly/>`; **what is
    /// not clear is writable**.
    pub writable: bool,
}

/// The disks of the domain in `xml`, at most [`MAX_GUEST_DISKS`]: more is an error, never a cut list.
pub fn guest_disks(xml: &[u8]) -> Result<Vec<GuestDisk>, XmlError> {
    let root = parse(xml)?;
    if root.name != "domain" {
        return Err(XmlError::NotADomain);
    }
    let mut disks = Vec::new();
    let in_devices = root
        .children
        .iter()
        .filter(|node| node.name == "devices")
        .flat_map(|devices| &devices.children)
        .filter(|node| node.name == "disk");
    for node in in_devices {
        if disks.len() >= MAX_GUEST_DISKS {
            return Err(XmlError::TooMany("disks"));
        }
        disks.push(disk(node));
    }
    Ok(disks)
}

fn disk(node: &Node) -> GuestDisk {
    let read_only = node.children.iter().any(|child| child.name == "readonly")
        || node.attr("device") == Some("cdrom");
    GuestDisk {
        source: source(node),
        writable: !read_only,
    }
}

fn source(node: &Node) -> GuestDiskSource {
    let Some(place) = node.children.iter().find(|child| child.name == "source") else {
        return GuestDiskSource::Other;
    };
    match node.attr("type") {
        Some("file") => path(place, "file").map_or(GuestDiskSource::Other, GuestDiskSource::File),
        Some("block") => path(place, "dev").map_or(GuestDiskSource::Other, GuestDiskSource::Block),
        Some("volume") => volume(place),
        Some("network") => GuestDiskSource::Network,
        _ => GuestDiskSource::Other,
    }
}

/// An absolute path of the host: `~/` is for profiles, not for the XML of a domain.
fn path(place: &Node, attribute: &str) -> Option<HostPath> {
    let text = place.attr(attribute)?;
    if !text.starts_with('/') {
        return None;
    }
    HostPath::new(text).ok()
}

fn volume(place: &Node) -> GuestDiskSource {
    let pool = place.attr("pool").and_then(|text| PoolName::new(text).ok());
    let name = place
        .attr("volume")
        .and_then(|text| VolumeName::new(text).ok());
    match (pool, name) {
        (Some(pool), Some(name)) => GuestDiskSource::PoolVolume { pool, name },
        _ => GuestDiskSource::Other,
    }
}

#[cfg(test)]
mod tests;
