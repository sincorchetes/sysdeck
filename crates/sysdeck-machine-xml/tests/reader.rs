use sysdeck_machine_spec::{BootDevice, CpuMode, DiskSource, FirmwareKind, MachineType};
use sysdeck_machine_xml::{LockReason, XmlError, read_domain};

/// What libvirt itself answers for a running domain: units in KiB, ids, addresses, aliases.
const LIVE: &str = r#"<?xml version="1.0"?>
<domain type='kvm' id='7'>
  <name>fedora</name>
  <uuid>5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11</uuid>
  <metadata><libosinfo:libosinfo xmlns:libosinfo="http://libosinfo.org/xmlns/libvirt/domain/1.0"/></metadata>
  <memory unit='KiB'>4194304</memory>
  <currentMemory unit='KiB'>2097152</currentMemory>
  <vcpu placement='static'>4</vcpu>
  <os>
    <type arch='x86_64' machine='pc-q35-9.1'>hvm</type>
    <loader readonly='yes' secure='yes' type='pflash'>/usr/share/OVMF/OVMF_CODE.fd</loader>
    <boot dev='hd'/>
  </os>
  <features><acpi/><apic/><vmport state='off'/></features>
  <cpu mode='host-passthrough' check='none' migratable='on'/>
  <devices>
    <emulator>/usr/bin/qemu-system-x86_64</emulator>
    <disk type='file' device='disk'>
      <driver name='qemu' type='qcow2' discard='unmap'/>
      <source file='/var/lib/libvirt/images/fedora.qcow2'/>
      <target dev='vda' bus='virtio'/>
      <address type='pci' domain='0x0000' bus='0x04' slot='0x00' function='0x0'/>
    </disk>
    <disk type='file' device='disk'>
      <driver name='qemu' type='qcow2'/>
      <source file='/var/lib/libvirt/images/odd.img'/>
      <target dev='hda' bus='ide'/>
    </disk>
    <interface type='network'>
      <mac address='52:54:00:aa:bb:cc'/>
      <source network='default'/>
      <model type='virtio'/>
      <address type='pci' domain='0x0000' bus='0x01' slot='0x00' function='0x0'/>
    </interface>
    <serial type='pty'><target type='isa-serial' port='0'/></serial>
  </devices>
</domain>"#;

fn read(xml: &str) -> sysdeck_machine_xml::ReadDomain {
    read_domain(xml.as_bytes()).expect("reads")
}

#[test]
fn a_live_domain_maps_what_it_can_and_lists_the_rest() {
    let domain = read(LIVE);
    let p = &domain.profile;
    assert_eq!(p.name.as_str(), "fedora");
    assert_eq!(p.memory.size.bytes(), 4 << 30);
    assert_eq!(
        (p.machine, p.firmware.kind, p.firmware.secure_boot),
        (MachineType::Q35, FirmwareKind::Uefi, true)
    );
    assert_eq!(
        (p.cpu.mode, p.cpu.cores.get()),
        (CpuMode::HostPassthrough, 4)
    );
    assert_eq!(p.boot, [BootDevice::Disk]);
    assert_eq!(p.disks.len(), 1);
    assert!(matches!(p.disks[0].source, DiskSource::File(_)));
    assert_eq!(p.networks.len(), 1);
    assert!(domain.exportable());
    for path in [
        "/domain/metadata",
        "/domain/currentMemory",
        "/domain/os/loader",
        "/domain/features/vmport",
        "/domain/cpu/@migratable",
        "/domain/devices/emulator",
        "/domain/devices/disk[1]/address",
        "/domain/devices/disk[2]",
        "/domain/devices/interface/address",
        "/domain/devices/serial",
    ] {
        assert!(
            domain.unmapped.contains(&path.to_owned()),
            "{path} in {:?}",
            domain.unmapped
        );
    }
    assert_eq!(domain.unmapped_count(), domain.unmapped.len());
}

#[test]
fn each_locking_element_locks_and_is_still_listed() {
    let cases = [
        (
            "<hostdev mode='subsystem' type='pci'/>",
            LockReason::Hostdev,
            "/domain/devices/hostdev",
        ),
        (
            "<disk type='block' device='disk'><source dev='/dev/sda'/><target dev='vdb' bus='virtio'/></disk>",
            LockReason::BlockDisk,
            "/domain/devices/disk",
        ),
        (
            "<seclabel type='none'/>",
            LockReason::SeclabelNone,
            "/domain/devices/seclabel",
        ),
    ];
    for (device, reason, path) in cases {
        let xml = LIVE.replace("<emulator>", &format!("{device}<emulator>"));
        let domain = read(&xml);
        assert!(domain.locked.contains(&reason), "{reason:?}");
        assert!(!domain.exportable());
        assert!(
            domain.unmapped.iter().any(|u| u.starts_with(path)),
            "{path}"
        );
    }
}

#[test]
fn the_qemu_namespace_locks_even_when_it_is_the_only_thing() {
    let xml = LIVE
        .replace(
            "<domain type='kvm' id='7'>",
            "<domain type='kvm' xmlns:qemu='http://libvirt.org/schemas/domain/qemu/1.0'>",
        )
        .replace(
            "</domain>",
            "<qemu:commandline><qemu:arg value='-x'/></qemu:commandline></domain>",
        );
    let domain = read(&xml);
    assert_eq!(domain.locked, [LockReason::QemuNamespace]);
    assert!(
        domain
            .unmapped
            .iter()
            .any(|u| u.contains("qemu:commandline"))
    );
}

#[test]
fn a_hostdev_the_scan_sees_even_inside_an_unmapped_element() {
    let xml = LIVE.replace(
        "<serial type='pty'>",
        "<weird><hostdev/></weird><serial type='pty'>",
    );
    assert_eq!(read(&xml).locked, [LockReason::Hostdev]);
}

#[test]
fn what_cannot_be_read_at_all_is_an_error() {
    let cases = [
        ("<other/>", XmlError::NotADomain),
        ("<domain/>", XmlError::Missing("name")),
        (
            "<domain><name>a</name></domain>",
            XmlError::Missing("memory"),
        ),
    ];
    for (xml, error) in cases {
        assert_eq!(read_domain(xml.as_bytes()).map(|_| ()), Err(error), "{xml}");
    }
    let no_name = LIVE.replace("<name>fedora</name>", "<name>not a valid name!</name>");
    assert!(matches!(
        read_domain(no_name.as_bytes()),
        Err(XmlError::Spec(_))
    ));
    let bad_unit = LIVE.replace("unit='KiB'>4194304", "unit='parsec'>4194304");
    assert_eq!(
        read_domain(bad_unit.as_bytes()).map(|_| ()),
        Err(XmlError::Invalid("memory unit"))
    );
}

#[test]
fn a_smaller_current_memory_is_listed_not_swallowed() {
    let same = LIVE.replace(">2097152<", ">4194304<");
    assert!(
        !read(&same)
            .unmapped
            .contains(&"/domain/currentMemory".to_owned())
    );
}

#[test]
fn a_topology_that_does_not_add_up_is_refused() {
    let xml = LIVE.replace(
        "<cpu mode='host-passthrough' check='none' migratable='on'/>",
        "<cpu mode='host-model'><topology sockets='1' cores='3' threads='1'/></cpu>",
    );
    assert_eq!(
        read_domain(xml.as_bytes()).map(|_| ()),
        Err(XmlError::Invalid("cpu topology"))
    );
}
