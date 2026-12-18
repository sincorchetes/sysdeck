//! Memory, CPU, firmware, boot order, clock and features.

use super::out::Out;
use crate::error::XmlError;
use sysdeck_machine_spec::{
    BootDevice, CpuMode, FirmwareKind, MachineType, Never, Profile, Template,
};

pub fn write(out: &mut Out, p: &Profile<Never>) -> Result<(), XmlError> {
    let bytes = p.memory.size.bytes().to_string();
    out.text("memory", &[("unit", "bytes")], &bytes)?;
    out.text("currentMemory", &[("unit", "bytes")], &bytes)?;
    if !p.shared_folders.is_empty() {
        out.open("memoryBacking", &[])?;
        out.empty("source", &[("type", "memfd")])?;
        out.empty("access", &[("mode", "shared")])?;
        out.close("memoryBacking")?;
    }
    let vcpus = sysdeck_machine_spec::Vcpus::of(&p.cpu)?;
    out.text("vcpu", &[("placement", "static")], &vcpus.get().to_string())?;
    write_os(out, p)?;
    out.open("features", &[])?;
    out.empty("acpi", &[])?;
    out.empty("apic", &[])?;
    if p.firmware.secure_boot {
        out.empty("smm", &[("state", "on")])?;
    }
    out.close("features")?;
    write_cpu(out, p)?;
    let offset = if p.template == Some(Template::Windows11) {
        "localtime"
    } else {
        "utc"
    };
    out.empty("clock", &[("offset", offset)])
}

fn write_os(out: &mut Out, p: &Profile<Never>) -> Result<(), XmlError> {
    let uefi = p.firmware.kind == FirmwareKind::Uefi;
    out.open("os", if uefi { &[("firmware", "efi")] } else { &[] })?;
    let machine = match p.machine {
        MachineType::Q35 => "q35",
        MachineType::Pc => "pc",
    };
    out.text("type", &[("arch", "x86_64"), ("machine", machine)], "hvm")?;
    if uefi {
        let secure = if p.firmware.secure_boot { "yes" } else { "no" };
        out.open("firmware", &[])?;
        out.empty("feature", &[("enabled", secure), ("name", "secure-boot")])?;
        out.close("firmware")?;
    }
    for entry in &p.boot {
        let dev = match entry {
            BootDevice::Cdrom => "cdrom",
            BootDevice::Disk => "hd",
            BootDevice::Network => "network",
        };
        out.empty("boot", &[("dev", dev)])?;
    }
    out.close("os")
}

fn write_cpu(out: &mut Out, p: &Profile<Never>) -> Result<(), XmlError> {
    let (mode, check) = match p.cpu.mode {
        CpuMode::HostPassthrough => ("host-passthrough", "none"),
        CpuMode::HostModel => ("host-model", "partial"),
        CpuMode::Named => ("custom", "none"),
    };
    let attrs: &[(&str, &str)] = if p.cpu.mode == CpuMode::Named {
        &[("mode", mode), ("match", "exact"), ("check", check)]
    } else {
        &[("mode", mode), ("check", check)]
    };
    out.open("cpu", attrs)?;
    if let Some(model) = &p.cpu.model {
        out.text("model", &[("fallback", "forbid")], model.as_str())?;
    }
    let (sockets, cores, threads) = (
        p.cpu.sockets.get().to_string(),
        p.cpu.cores.get().to_string(),
        p.cpu.threads.get().to_string(),
    );
    out.empty(
        "topology",
        &[
            ("sockets", &sockets),
            ("cores", &cores),
            ("threads", &threads),
        ],
    )?;
    out.close("cpu")
}
