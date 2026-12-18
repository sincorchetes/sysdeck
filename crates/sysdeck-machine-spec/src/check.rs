//! The checks that serde cannot do: counts, uniqueness, buses, firmware, paths, host devices.

use crate::device::{Disk, DiskBus, DiskSource, NetKind};
use crate::error::SpecError;
use crate::hostdev::{HostDevice, HostDeviceKind};
use crate::ids::{MacSetting, PciAddress, UsbId};
use crate::limits::{
    MAX_BOOT, MAX_DISKS, MAX_HOST_DEVICES, MAX_MEMORY, MAX_NETWORKS, MAX_SHARED_FOLDERS, MIN_DISK,
    MIN_MEMORY,
};
use crate::path::check_share_source;
use crate::schema::{BootDevice, CpuMode, FirmwareKind, MachineType, Profile, Vcpus};
use crate::state::{Draft, HostContext};
use std::collections::HashSet;
use std::hash::Hash;

fn bounded<T>(items: &[T], what: &'static str, max: usize) -> Result<(), SpecError> {
    if items.len() > max {
        return Err(SpecError::TooMany { what, max });
    }
    Ok(())
}

fn all_distinct<T: Eq + Hash>(
    items: impl Iterator<Item = T>,
    reason: &'static str,
) -> Result<(), SpecError> {
    let mut seen = HashSet::new();
    if items.into_iter().all(|item| seen.insert(item)) {
        Ok(())
    } else {
        Err(SpecError::Conflict(reason))
    }
}

/// Cross-checks a parsed profile against the host and gives the `Draft` the review screen shows.
pub fn check(profile: Profile<HostDevice>, host: &HostContext) -> Result<Draft, SpecError> {
    bounded(&profile.disks, "disks", MAX_DISKS)?;
    bounded(&profile.networks, "networks", MAX_NETWORKS)?;
    bounded(&profile.host_devices, "host devices", MAX_HOST_DEVICES)?;
    bounded(
        &profile.shared_folders,
        "shared folders",
        MAX_SHARED_FOLDERS,
    )?;
    bounded(&profile.boot, "boot entries", MAX_BOOT)?;
    all_distinct(
        profile.disks.iter().map(|d| &d.id),
        "two disks have the same id",
    )?;
    all_distinct(
        profile.shared_folders.iter().map(|s| &s.tag),
        "two shared folders have the same tag",
    )?;
    all_distinct(profile.boot.iter(), "a boot entry is listed twice")?;
    let macs = profile.networks.iter().filter_map(|n| match n.mac {
        MacSetting::Fixed(mac) => Some(mac),
        MacSetting::Auto => None,
    });
    all_distinct(macs, "two cards have the same MAC address")?;
    check_boot(&profile)?;
    profile
        .disks
        .iter()
        .try_for_each(|disk| check_disk(disk, &profile, host))?;
    profile.networks.iter().try_for_each(check_network)?;
    for share in &profile.shared_folders {
        check_share_source(&share.host_path, &host.home)?;
    }
    check_firmware(&profile)?;
    let vcpus = check_sizes(&profile)?;
    check_host_devices(&profile.host_devices)?;
    let findings = crate::danger::findings(&profile, host, vcpus);
    Ok(Draft::new(profile, findings))
}

fn check_boot(profile: &Profile<HostDevice>) -> Result<(), SpecError> {
    for entry in &profile.boot {
        let present = match entry {
            BootDevice::Cdrom => profile.disks.iter().any(|d| d.cdrom),
            BootDevice::Disk => profile.disks.iter().any(|d| !d.cdrom),
            BootDevice::Network => !profile.networks.is_empty(),
        };
        if !present {
            return Err(SpecError::Conflict(
                "a boot entry names a device the machine does not have",
            ));
        }
    }
    Ok(())
}

fn check_disk(
    disk: &Disk,
    profile: &Profile<HostDevice>,
    host: &HostContext,
) -> Result<(), SpecError> {
    if disk.cdrom {
        if disk.bus == DiskBus::Nvme {
            return Err(SpecError::Conflict("a CD-ROM is on sata, scsi or virtio"));
        }
        if matches!(disk.source, DiskSource::New(_)) {
            return Err(SpecError::Conflict(
                "a CD-ROM has an image, it cannot be a new volume",
            ));
        }
    } else if disk.sha256.is_some() {
        return Err(SpecError::Conflict("`sha256` is for CD-ROM images"));
    }
    if disk.bus == DiskBus::Nvme && profile.machine != MachineType::Q35 {
        return Err(SpecError::Conflict("an nvme disk needs the q35 machine"));
    }
    match &disk.source {
        DiskSource::New(new) if new.size.bytes() < MIN_DISK => {
            Err(SpecError::invalid("size", "a disk is at least 1MiB"))
        }
        DiskSource::File(file) => host.allowed.permits(&file.path, &host.home),
        _ => Ok(()),
    }
}

fn check_network(card: &crate::device::Network) -> Result<(), SpecError> {
    match (card.kind, &card.network, &card.device) {
        (NetKind::Nat, Some(_), None) | (NetKind::Bridge | NetKind::Macvtap, None, Some(_)) => {
            Ok(())
        }
        (NetKind::Nat, _, _) => Err(SpecError::Conflict(
            "a nat card names a `network` and no `device`",
        )),
        _ => Err(SpecError::Conflict(
            "a bridge or macvtap card names a `device` and no `network`",
        )),
    }
}

fn check_firmware(profile: &Profile<HostDevice>) -> Result<(), SpecError> {
    if profile.firmware.secure_boot
        && (profile.firmware.kind != FirmwareKind::Uefi || profile.machine != MachineType::Q35)
    {
        return Err(SpecError::Conflict(
            "secure boot needs uefi and the q35 machine",
        ));
    }
    Ok(())
}

fn check_sizes(profile: &Profile<HostDevice>) -> Result<Vcpus, SpecError> {
    if (profile.cpu.mode == CpuMode::Named) != profile.cpu.model.is_some() {
        return Err(SpecError::Conflict(
            "`model` goes with mode `named`, and only with it",
        ));
    }
    let memory = profile.memory.size.bytes();
    if !(MIN_MEMORY..=MAX_MEMORY).contains(&memory) {
        return Err(SpecError::invalid("memory", "between 16MiB and 4TiB"));
    }
    Vcpus::of(&profile.cpu)
}

fn check_host_devices(devices: &[HostDevice]) -> Result<(), SpecError> {
    let mut pci: Vec<PciAddress> = Vec::new();
    let mut usb: Vec<UsbId> = Vec::new();
    for device in devices {
        match device.kind()? {
            HostDeviceKind::Pci => pci.extend(device.pci.iter().chain(&device.also).copied()),
            HostDeviceKind::Usb => usb.extend(device.usb),
        }
    }
    all_distinct(pci.into_iter(), "a PCI function is listed twice")?;
    all_distinct(usb.into_iter(), "a USB device is listed twice")
}
