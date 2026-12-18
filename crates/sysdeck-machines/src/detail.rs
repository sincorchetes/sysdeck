//! What the panel shows of one machine, from its XML: read by `sysdeck-machine-xml` (bounded, no
//! entities), and kept as text that was sanitized. Nothing is written back; the XML stays libvirt's.

use crate::text::clean;
use sysdeck_libvirt::{DomainXml, XmlHash};
use sysdeck_machine_xml::{ReadDomain, read_domain};

/// The most characters of one value on screen.
const VALUE: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    /// `(key of the translated label, value)`.
    pub lines: Vec<(&'static str, String)>,
    /// The keys of the reasons that lock the machine (`LockReason::code`).
    pub locked: Vec<&'static str>,
    /// How many elements of the XML the panel does not show.
    pub unmapped: usize,
    /// The hash of the XML that was read: what an action pins when the user had this on screen.
    pub hash: XmlHash,
}

/// The enum names of the schema are hardware words (`q35`, `uefi`, `virtio`): shown as they are.
fn word(value: &impl std::fmt::Debug) -> String {
    format!("{value:?}").to_lowercase()
}

pub fn of(xml: &DomainXml) -> Option<Detail> {
    read_domain(xml.as_bytes())
        .ok()
        .map(|read| from_read(&read, xml.hash()))
}

fn from_read(read: &ReadDomain, hash: XmlHash) -> Detail {
    let p = &read.profile;
    let mut lines = vec![
        ("detail_machine", word(&p.machine)),
        ("detail_firmware", word(&p.firmware.kind)),
        (
            "detail_cpu",
            format!(
                "{} x {} x {} ({})",
                p.cpu.sockets.get(),
                p.cpu.cores.get(),
                p.cpu.threads.get(),
                word(&p.cpu.mode)
            ),
        ),
        ("detail_memory", p.memory.size.to_string()),
        (
            "detail_boot",
            p.boot.iter().map(word).collect::<Vec<_>>().join(", "),
        ),
        ("detail_video", word(&p.video)),
    ];
    if let Some(graphics) = &p.graphics {
        lines.push((
            "detail_graphics",
            format!("{} ({})", word(&graphics.kind), word(&graphics.listen)),
        ));
    }
    for disk in &p.disks {
        let kind = if disk.cdrom { "cdrom" } else { "disk" };
        lines.push((
            "detail_disk",
            format!("{} ({kind}, {})", disk.id, word(&disk.bus)),
        ));
    }
    for network in &p.networks {
        lines.push((
            "detail_network",
            format!("{} ({})", word(&network.kind), word(&network.model)),
        ));
    }
    Detail {
        lines: lines
            .into_iter()
            .map(|(key, value)| (key, clean(&value, VALUE)))
            .collect(),
        locked: read.locked.iter().map(|reason| reason.code()).collect(),
        unmapped: read.unmapped_count(),
        hash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<domain type='kvm'><name>dev</name>\
        <uuid>5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11</uuid>\
        <memory unit='KiB'>2097152</memory><vcpu>2</vcpu>\
        <os><type arch='x86_64' machine='q35'>hvm</type><boot dev='hd'/></os>\
        <devices>\
        <disk type='file' device='disk'><driver name='qemu' type='qcow2'/>\
        <source file='/home/u/.local/share/libvirt/images/dev-system.qcow2'/>\
        <target dev='vda' bus='virtio'/></disk>\
        <interface type='network'><source network='default'/><model type='virtio'/></interface>\
        <video><model type='virtio'/></video>\
        </devices></domain>";

    fn detail(xml: &str) -> Option<Detail> {
        of(&DomainXml::new(xml.as_bytes()).unwrap())
    }

    #[test]
    fn a_plain_domain_shows_its_hardware() {
        let d = detail(XML).unwrap();
        let get = |key: &str| {
            d.lines
                .iter()
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(get("detail_machine"), ["q35"]);
        assert_eq!(get("detail_memory"), ["2GiB"]);
        assert_eq!(get("detail_cpu").len(), 1);
        assert!(
            get("detail_cpu")[0].starts_with("1 x 2 x 1"),
            "{:?}",
            get("detail_cpu")
        );
        assert_eq!(get("detail_boot"), ["disk"]);
        assert_eq!(get("detail_disk").len(), 1);
        assert!(get("detail_disk")[0].contains("virtio"));
        assert_eq!(get("detail_network").len(), 1);
        assert!(d.locked.is_empty());
    }

    #[test]
    fn the_detail_carries_the_hash_of_the_xml_it_was_read_from() {
        let xml = DomainXml::new(XML.as_bytes()).unwrap();
        assert_eq!(of(&xml).unwrap().hash, xml.hash());
    }

    #[test]
    fn a_domain_that_cannot_be_read_has_no_detail() {
        assert!(detail("<notadomain/>").is_none());
        assert!(detail("<domain><name>x</name>").is_none());
        assert!(detail("").is_none());
    }

    #[test]
    fn what_locks_a_machine_and_what_is_not_shown_are_reported() {
        let xml = XML.replace(
            "</devices>",
            "<hostdev mode='subsystem' type='pci' managed='yes'/><watchdog model='i6300esb'/></devices>",
        );
        let d = detail(&xml).unwrap();
        assert_eq!(d.locked, ["machines.lock.hostdev"]);
        assert!(d.unmapped >= 1);
    }

    #[test]
    fn values_have_no_control_characters_and_are_cut() {
        let long = "n".repeat(500);
        let cleaned = clean(&format!("a\u{1b}{long}"), VALUE);
        assert_eq!(cleaned.chars().count(), VALUE);
        assert!(!cleaned.contains('\u{1b}'));
    }
}
