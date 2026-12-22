#![allow(clippy::unwrap_used)]

use super::*;

fn domain(devices: &str) -> Vec<u8> {
    format!(
        "<domain type='kvm'><name>vm</name><memory unit='KiB'>1</memory><devices>{devices}</devices></domain>"
    )
    .into_bytes()
}

fn one(disk: &str) -> GuestDisk {
    let mut disks = guest_disks(&domain(disk)).unwrap();
    assert_eq!(disks.len(), 1, "{disk}");
    disks.remove(0)
}

fn path(text: &str) -> HostPath {
    HostPath::new(text).unwrap()
}

#[test]
fn a_file_a_device_and_a_volume_of_a_pool_are_told_apart() {
    assert_eq!(
        one(
            "<disk type='file' device='disk'><source file='/var/lib/libvirt/images/a.qcow2'/></disk>"
        ),
        GuestDisk {
            source: GuestDiskSource::File(path("/var/lib/libvirt/images/a.qcow2")),
            writable: true,
        }
    );
    assert_eq!(
        one("<disk type='block' device='disk'><source dev='/dev/vg0/vm'/></disk>").source,
        GuestDiskSource::Block(path("/dev/vg0/vm"))
    );
    assert_eq!(
        one("<disk type='volume' device='disk'><source pool='default' volume='a.qcow2'/></disk>")
            .source,
        GuestDiskSource::PoolVolume {
            pool: PoolName::new("default").unwrap(),
            name: VolumeName::new("a.qcow2").unwrap(),
        }
    );
    assert_eq!(
        one("<disk type='network' device='disk'><source protocol='rbd' name='p/i'/></disk>").source,
        GuestDiskSource::Network
    );
}

#[test]
fn a_cdrom_and_a_readonly_disk_are_not_writable_and_nothing_else_is() {
    let cdrom = "<disk type='file' device='cdrom'><source file='/iso/a.iso'/></disk>";
    let readonly = "<disk type='file' device='disk'><source file='/a.img'/><readonly/></disk>";
    assert!(!one(cdrom).writable);
    assert!(!one(readonly).writable);
    for writable in [
        "<disk type='file' device='disk'><source file='/a.img'/></disk>",
        "<disk type='block' device='lun'><source dev='/dev/sdb'/></disk>",
        "<disk type='file' device='floppy'><source file='/a.img'/></disk>",
        "<disk><source file='/a.img'/></disk>",
        "<disk type='file' device='disk'/>",
    ] {
        assert!(one(writable).writable, "{writable}");
    }
}

#[test]
fn what_cannot_be_placed_is_other_and_never_left_out() {
    for odd in [
        "<disk type='dir' device='disk'><source dir='/srv/x'/></disk>",
        "<disk type='nvme' device='disk'><source type='pci'/></disk>",
        "<disk type='file' device='disk'/>",
        "<disk device='disk'><source file='/a.img'/></disk>",
        "<disk type='file' device='disk'><source file='relative.img'/></disk>",
        "<disk type='file' device='disk'><source file='~/a.img'/></disk>",
        "<disk type='file' device='disk'><source file='/a/../b.img'/></disk>",
        "<disk type='file' device='disk'><source/></disk>",
        "<disk type='block' device='disk'><source file='/a.img'/></disk>",
        "<disk type='volume' device='disk'><source pool='default'/></disk>",
        "<disk type='volume' device='disk'><source volume='a.qcow2'/></disk>",
    ] {
        assert_eq!(one(odd).source, GuestDiskSource::Other, "{odd}");
    }
}

#[test]
fn every_disk_counts_and_the_order_is_the_document() {
    let disks = guest_disks(&domain(
        "<disk type='file' device='disk'><source file='/a.img'/></disk>\
         <controller type='scsi'/>\
         <disk type='block' device='disk'><source dev='/dev/vg/b'/></disk>\
         <disk type='network' device='disk'><source protocol='nbd'/></disk>\
         <disk type='dir' device='disk'><source dir='/d'/></disk>",
    ))
    .unwrap();
    let kinds: Vec<&str> = disks
        .iter()
        .map(|disk| match disk.source {
            GuestDiskSource::File(_) => "file",
            GuestDiskSource::Block(_) => "block",
            GuestDiskSource::Network => "network",
            GuestDiskSource::PoolVolume { .. } => "volume",
            GuestDiskSource::Other => "other",
        })
        .collect();
    assert_eq!(kinds, ["file", "block", "network", "other"]);
}

#[test]
fn a_disk_that_read_domain_leaves_out_is_still_here() {
    let xml = domain(
        "<disk type='file' device='disk'><source file='/a.img'/><target dev='vda' bus='virtio'/></disk>\
         <disk type='block' device='disk'><source dev='/dev/vg/b'/><target dev='vdb' bus='virtio'/></disk>",
    );
    assert_eq!(guest_disks(&xml).unwrap().len(), 2);
    let mapped = crate::read_domain(&xml).map_or(0, |read| read.profile.disks.len());
    assert!(mapped < 2, "the reader of profiles keeps {mapped}");
}

#[test]
fn only_the_disks_of_devices_count() {
    let xml = b"<domain type='kvm'><name>vm</name>\
        <disk type='file'><source file='/stray.img'/></disk>\
        <devices><controller><disk type='file'><source file='/inner.img'/></disk></controller></devices>\
        </domain>";
    assert_eq!(guest_disks(xml).unwrap(), []);
}

#[test]
fn two_devices_elements_are_both_read() {
    let xml = b"<domain type='kvm'>\
        <devices><disk type='file'><source file='/a.img'/></disk></devices>\
        <devices><disk type='file'><source file='/b.img'/></disk></devices>\
        </domain>";
    assert_eq!(guest_disks(xml).unwrap().len(), 2);
}

#[test]
fn a_domain_with_no_disk_has_an_empty_list() {
    assert_eq!(guest_disks(&domain("")).unwrap(), []);
    assert_eq!(guest_disks(b"<domain/>").unwrap(), []);
}

#[test]
fn the_bound_is_exact_and_going_over_it_is_an_error_and_not_a_cut_list() {
    let disk = "<disk type='file' device='disk'><source file='/a.img'/></disk>";
    let at = disk.repeat(MAX_GUEST_DISKS);
    assert_eq!(guest_disks(&domain(&at)).unwrap().len(), MAX_GUEST_DISKS);
    let over = disk.repeat(MAX_GUEST_DISKS + 1);
    assert_eq!(guest_disks(&domain(&over)), Err(XmlError::TooMany("disks")));
}

#[test]
fn what_is_not_a_domain_or_not_xml_is_an_error() {
    assert_eq!(guest_disks(b"<network/>"), Err(XmlError::NotADomain));
    assert_eq!(guest_disks(b"<domain"), Err(XmlError::Malformed));
    assert_eq!(
        guest_disks(b"<!DOCTYPE d [<!ENTITY e 'x'>]><domain/>"),
        Err(XmlError::Doctype)
    );
    let big = vec![b' '; crate::limits::MAX_XML_BYTES + 1];
    assert_eq!(guest_disks(&big), Err(XmlError::TooLarge));
}

#[test]
fn a_path_with_a_control_or_a_bidi_character_never_gets_in() {
    let xml = "<domain><devices><disk type='file'><source file='/a\u{202e}b.img'/></disk></devices></domain>";
    assert_eq!(guest_disks(xml.as_bytes()), Err(XmlError::ControlCharacter));
}
