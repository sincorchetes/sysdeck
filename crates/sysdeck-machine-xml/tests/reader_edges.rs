//! The edges of what the reader consumes: each clause of a rule is the only one that fails once.

use sysdeck_machine_spec::{CpuMode, MachineType};
use sysdeck_machine_xml::{LockReason, XmlError, limits::MAX_XML_BYTES, read_domain};

fn domain(os_machine: &str, extra: &str) -> String {
    format!(
        "<domain><name>a</name><memory unit='GiB'>1</memory><vcpu>2</vcpu>\
         <os><type arch='x86_64' machine='{os_machine}'>hvm</type></os>{extra}</domain>"
    )
}

fn read(xml: &str) -> sysdeck_machine_xml::ReadDomain {
    read_domain(xml.as_bytes()).expect("reads")
}

fn is_listed(xml: &str, path: &str) -> bool {
    read(xml).unmapped.iter().any(|u| u == path)
}

#[test]
fn only_the_exact_shared_memory_of_virtiofs_is_consumed() {
    let backing = |inner: &str, attr: &str| {
        domain(
            "q35",
            &format!("<memoryBacking{attr}>{inner}</memoryBacking>"),
        )
    };
    let source = "<source type='memfd'/>";
    let access = "<access mode='shared'/>";
    let exact = backing(&format!("{source}{access}"), "");
    assert!(!is_listed(&exact, "/domain/memoryBacking"));
    let refused = [
        backing(&format!("{source}{access}"), " nosharepages='1'"),
        backing(&format!("{source}{access}<nosharepages/>"), ""),
        backing(source, ""),
        backing(&format!("<source type='file'/>{access}"), ""),
        backing(&format!("{source}<access mode='private'/>"), ""),
        backing(&format!("<access type='memfd'/>{access}"), ""),
        backing(&format!("{source}<source mode='shared'/>"), ""),
        backing(&format!("<source type='memfd' extra='1'/>{access}"), ""),
        backing(&format!("{source}<access mode='shared' extra='1'/>"), ""),
    ];
    for xml in refused {
        assert!(is_listed(&xml, "/domain/memoryBacking"), "{xml}");
    }
}

#[test]
fn the_machine_type_is_one_of_the_two_families_or_an_error() {
    for (name, machine) in [
        ("q35", MachineType::Q35),
        ("pc-q35-9.1", MachineType::Q35),
        ("pc", MachineType::Pc),
        ("pc-i440fx-9.1", MachineType::Pc),
    ] {
        assert_eq!(read(&domain(name, "")).profile.machine, machine, "{name}");
    }
    for name in ["virt", "microvm", "pc-other", "q35x"] {
        let result = read_domain(domain(name, "").as_bytes()).map(|_| ());
        assert_eq!(result, Err(XmlError::Invalid("machine type")), "{name}");
    }
}

#[test]
fn a_model_belongs_to_a_named_cpu_only() {
    let host_model = "<cpu mode='host-model'><model fallback='forbid'>Skylake-Client</model></cpu>";
    let hosted = read(&domain("q35", host_model));
    assert_eq!(hosted.profile.cpu.mode, CpuMode::HostModel);
    assert!(hosted.profile.cpu.model.is_none());
    assert!(hosted.unmapped.contains(&"/domain/cpu/model".to_owned()));
    let named = read(&domain(
        "q35",
        "<cpu mode='custom'><model>Nehalem</model></cpu>",
    ));
    assert_eq!(named.profile.cpu.model.expect("model").as_str(), "Nehalem");
}

#[test]
fn a_device_is_mapped_only_by_the_function_of_its_own_kind() {
    let devices =
        "<devices><controller type='scsi' model='virtio'/><memballoon model='none'/></devices>";
    let plain = read(&domain("q35", devices));
    assert!(!plain.profile.memory.balloon);
    assert!(
        plain
            .unmapped
            .contains(&"/domain/devices/controller".to_owned())
    );
    let balloon =
        "<devices><controller type='scsi' model='virtio'/><memballoon model='virtio'/></devices>";
    assert!(read(&domain("q35", balloon)).profile.memory.balloon);
}

#[test]
fn a_machine_can_be_exactly_as_large_as_the_bound_and_not_one_byte_more() {
    let fill = |total: usize| {
        let head = domain("q35", "<!--");
        let head = head.trim_end_matches("</domain>");
        let tail = "--></domain>";
        let pad = total - head.len() - tail.len();
        format!("{head}{}{tail}", "x".repeat(pad))
    };
    assert_eq!(fill(MAX_XML_BYTES).len(), MAX_XML_BYTES);
    assert!(read_domain(fill(MAX_XML_BYTES).as_bytes()).is_ok());
    assert_eq!(
        read_domain(fill(MAX_XML_BYTES + 1).as_bytes()).map(|_| ()),
        Err(XmlError::TooLarge)
    );
}

#[test]
fn the_total_of_attributes_stops_at_exactly_fifty_thousand() {
    let element = |n: usize| {
        let attrs: String = (0..n).map(|i| format!(" k{i}='v'")).collect();
        format!("<a{attrs}/>")
    };
    let doc = |total: usize| {
        let (full, rest) = (total / 64, total % 64);
        format!(
            "<domain>{}{}</domain>",
            element(64).repeat(full),
            element(rest)
        )
    };
    assert_ne!(
        read_domain(doc(50_000).as_bytes()).map(|_| ()),
        Err(XmlError::TooMany("attributes"))
    );
    assert_eq!(
        read_domain(doc(50_001).as_bytes()).map(|_| ()),
        Err(XmlError::TooMany("attributes"))
    );
}

#[test]
fn the_qemu_namespace_is_found_by_its_declaration_or_by_its_address() {
    let by_prefix = "<domain xmlns:qemu='urn:other'/>";
    let by_address = "<domain foo='http://libvirt.org/schemas/domain/qemu/1.0'/>";
    for xml in [by_prefix, by_address] {
        let tree = sysdeck_machine_xml::read_domain(xml.as_bytes());
        assert!(matches!(tree, Err(XmlError::Missing(_))), "{xml}");
    }
    let locked = |extra: &str| read(&domain("q35", extra)).locked;
    assert_eq!(
        locked("<x xmlns:qemu='urn:other'/>"),
        vec![LockReason::QemuNamespace]
    );
    assert_eq!(
        locked("<x foo='http://libvirt.org/schemas/domain/qemu/1.0'/>"),
        vec![LockReason::QemuNamespace]
    );
    assert_eq!(locked("<x xmlns:other='urn:other'/>"), vec![]);
}

#[test]
fn every_lock_reason_has_its_own_key_for_the_translation() {
    use LockReason::*;
    let all = [
        (QemuNamespace, "machines.lock.qemu_namespace"),
        (Hostdev, "machines.lock.hostdev"),
        (BlockDisk, "machines.lock.block_disk"),
        (SeclabelNone, "machines.lock.seclabel_none"),
        (LaunchSecurity, "machines.lock.launch_security"),
        (LockedMemory, "machines.lock.locked_memory"),
        (Script, "machines.lock.script"),
        (EthernetCard, "machines.lock.ethernet_card"),
        (HostCharDevice, "machines.lock.host_char_device"),
        (ExposedGraphics, "machines.lock.exposed_graphics"),
        (SysdeckMetadata, "machines.lock.sysdeck_metadata"),
    ];
    for (reason, code) in all {
        assert_eq!(reason.code(), code);
    }
}
