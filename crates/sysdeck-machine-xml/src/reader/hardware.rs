//! Memory, CPU, firmware, boot order and clock of a domain.

use super::units::bytes_of;
use crate::error::XmlError;
use crate::tree::Node;
use sysdeck_machine_spec::{
    BootDevice, ByteSize, Cores, Cpu, CpuMode, CpuModel, FirmwareKind, MachineType, Ranged,
    Sockets, Template, Threads,
};

pub struct Hardware {
    pub machine: MachineType,
    pub template: Option<Template>,
    pub boot: Vec<BootDevice>,
    pub firmware: FirmwareKind,
    pub secure_boot: bool,
    pub cpu: Cpu,
    pub memory: ByteSize,
}

pub fn map(domain: &mut Node) -> Result<Hardware, XmlError> {
    let memory = domain
        .take_child("memory")
        .ok_or(XmlError::Missing("memory"))?;
    let bytes = bytes_of(memory)?;
    take_current_memory_if_equal(domain, bytes);
    take_shared_memory(domain);
    let vcpus = vcpus(domain)?;
    let os = domain.take_child("os").ok_or(XmlError::Missing("os"))?;
    let (machine, firmware, secure_boot, boot) = os_of(os)?;
    if let Some(features) = domain.take_child("features") {
        features.take_child("acpi");
        features.take_child("apic");
        if let Some(smm) = features.take_child("smm") {
            smm.take_attr("state");
        }
    }
    let cpu = cpu_of(domain, vcpus)?;
    let template = domain.take_child("clock").and_then(|clock| {
        (clock.take_attr("offset").as_deref() == Some("localtime")).then_some(Template::Windows11)
    });
    Ok(Hardware {
        machine,
        template,
        boot,
        firmware,
        secure_boot,
        cpu,
        memory: ByteSize::new(bytes)?,
    })
}

/// `currentMemory` is carried only when it says the same as `memory`; a smaller one is a
/// balloon in use that the profile cannot hold, so it is left to be listed.
fn take_current_memory_if_equal(domain: &mut Node, bytes: u64) {
    let same = domain
        .children
        .iter()
        .find(|c| !c.taken && c.name == "currentMemory")
        .is_some_and(|c| bytes_of(&mut c.clone()) == Ok(bytes));
    if same && let Some(current) = domain.take_child("currentMemory") {
        current.take_attr("unit");
    }
}

/// The shared memory of virtiofs, exactly as the writer makes it; any other backing is listed.
fn take_shared_memory(domain: &mut Node) {
    let Some(backing) = domain
        .children
        .iter_mut()
        .find(|c| !c.taken && c.name == "memoryBacking")
    else {
        return;
    };
    let is = |c: &Node, name: &str, key: &str, value: &str| {
        c.name == name && c.attrs.len() == 1 && c.attr(key) == Some(value)
    };
    let exact = backing.attrs.is_empty()
        && backing.children.len() == 2
        && is(&backing.children[0], "source", "type", "memfd")
        && is(&backing.children[1], "access", "mode", "shared");
    if exact {
        backing.taken = true;
        for child in &mut backing.children {
            child.taken = true;
            child.attrs.clear();
        }
    }
}

fn vcpus(domain: &mut Node) -> Result<u32, XmlError> {
    let vcpu = domain.take_child("vcpu").ok_or(XmlError::Missing("vcpu"))?;
    vcpu.take_attr("placement");
    vcpu.content()
        .parse()
        .map_err(|_| XmlError::Invalid("vcpu"))
}

fn os_of(os: &mut Node) -> Result<(MachineType, FirmwareKind, bool, Vec<BootDevice>), XmlError> {
    let efi = os.take_attr("firmware").as_deref() == Some("efi");
    let kind = os.take_child("type").ok_or(XmlError::Missing("os type"))?;
    kind.take_attr("arch");
    let machine = match kind.take_attr("machine").as_deref() {
        Some(m) if m == "q35" || m.starts_with("pc-q35") => MachineType::Q35,
        Some(m) if m == "pc" || m.starts_with("pc-i440fx") => MachineType::Pc,
        _ => return Err(XmlError::Invalid("machine type")),
    };
    let mut secure = false;
    if let Some(firmware) = os.take_child("firmware") {
        for feature in firmware.children.iter_mut().filter(|f| f.name == "feature") {
            if feature.attr("name") == Some("secure-boot") {
                secure = feature.attr("enabled") == Some("yes");
                feature.taken = true;
                feature.attrs.clear();
            }
        }
    }
    let loader = os.children.iter().find(|c| c.name == "loader");
    let uefi = efi || loader.is_some_and(|l| l.attr("type") == Some("pflash"));
    secure |= loader.is_some_and(|l| l.attr("secure") == Some("yes"));
    let mut boot = Vec::new();
    for entry in os.children.iter_mut().filter(|c| c.name == "boot") {
        let device = match entry.attr("dev") {
            Some("hd") => BootDevice::Disk,
            Some("cdrom") => BootDevice::Cdrom,
            Some("network") => BootDevice::Network,
            _ => continue,
        };
        entry.taken = true;
        entry.attrs.clear();
        boot.push(device);
    }
    let kind = if uefi {
        FirmwareKind::Uefi
    } else {
        FirmwareKind::Bios
    };
    Ok((machine, kind, secure, boot))
}

fn cpu_of(domain: &mut Node, vcpus: u32) -> Result<Cpu, XmlError> {
    let flat = |mode, model| -> Result<Cpu, XmlError> {
        Ok(Cpu {
            mode,
            model,
            sockets: Sockets::new(1)?,
            cores: Cores::new(vcpus)?,
            threads: Threads::new(1)?,
        })
    };
    let Some(cpu) = domain.take_child("cpu") else {
        return flat(CpuMode::HostModel, None);
    };
    cpu.take_attr("check");
    cpu.take_attr("match");
    let mode = match cpu.take_attr("mode").as_deref() {
        Some("host-passthrough") => CpuMode::HostPassthrough,
        Some("host-model") | None => CpuMode::HostModel,
        Some("custom") => CpuMode::Named,
        _ => return Err(XmlError::Invalid("cpu mode")),
    };
    let model = if mode == CpuMode::Named {
        cpu.take_child("model")
            .map(|model| {
                model.take_attr("fallback");
                CpuModel::new(model.content())
            })
            .transpose()?
    } else {
        None
    };
    let Some(topology) = cpu.take_child("topology") else {
        return flat(mode, model);
    };
    let mut count = |name: &str| -> Result<u32, XmlError> {
        topology
            .take_attr(name)
            .ok_or(XmlError::Missing("cpu topology"))?
            .parse()
            .map_err(|_| XmlError::Invalid("cpu topology"))
    };
    let (sockets, cores, threads) = (count("sockets")?, count("cores")?, count("threads")?);
    if u64::from(sockets) * u64::from(cores) * u64::from(threads) != u64::from(vcpus) {
        return Err(XmlError::Invalid("cpu topology"));
    }
    Ok(Cpu {
        mode,
        model,
        sockets: Ranged::new(sockets)?,
        cores: Ranged::new(cores)?,
        threads: Ranged::new(threads)?,
    })
}
