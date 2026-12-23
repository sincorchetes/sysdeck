//! Where each disk of a machine is, from the point of view of one run: on the volume it snapshots, on
//! something else, or not known. The plan (`sysdeck-backup-guest`) takes it from here.

use sysdeck_backup_guest::{Disk, Placement};
use sysdeck_backup_snap::Source;
use sysdeck_machine_xml::{GuestDisk, GuestDiskSource};

use crate::{
    host::{Dev, Host, Kind},
    mountinfo::mount_at,
    reach::{Reach, reaches},
};

/// The volume of a run, as root recorded it: the source and the path it has on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeOfRun {
    pub source: Source,
    /// The path in `/etc/sysdeck/backup-volumes`: where the volume is mounted.
    pub mount_point: String,
}

/// What of the volume is known now, once for all the disks of all the machines.
struct Volume {
    /// The file system that is mounted there; `None` when nothing proves that it is the volume.
    fs: Option<Dev>,
    /// The block device of a logical volume (`/dev/<vg>/<lv>`).
    node: Option<Dev>,
}

fn volume<H: Host>(host: &H, run: &VolumeOfRun) -> Volume {
    let mount = host
        .mountinfo()
        .ok()
        .and_then(|table| mount_at(&table, &run.mount_point));
    match &run.source {
        Source::Lvm { vg, lv } => {
            let node = host
                .identify(&format!("/dev/{vg}/{lv}"))
                .ok()
                .filter(|node| node.kind == Kind::Block)
                .map(|node| node.rdev);
            // What is mounted at the path has to be the logical volume itself: a path that is not
            // where the volume is mounted proves nothing about it.
            let fs = mount
                .map(|mount| mount.dev)
                .filter(|dev| Some(*dev) == node);
            Volume { fs, node }
        }
        Source::Zfs(_) => Volume {
            fs: mount.filter(|m| m.fstype == "zfs").map(|m| m.dev),
            node: None,
        },
        Source::Btrfs { .. } => Volume {
            fs: mount.filter(|m| m.fstype == "btrfs").map(|m| m.dev),
            node: None,
        },
    }
}

/// The disks of a machine, placed. Order and `writable` are the ones of `disks`.
pub fn place_disks<H: Host>(host: &H, run: &VolumeOfRun, disks: &[GuestDisk]) -> Vec<Disk> {
    let volume = volume(host, run);
    disks
        .iter()
        .map(|disk| Disk {
            placement: place(host, run, &volume, &disk.source),
            writable: disk.writable,
        })
        .collect()
}

fn place<H: Host>(
    host: &H,
    run: &VolumeOfRun,
    volume: &Volume,
    source: &GuestDiskSource,
) -> Placement {
    match source {
        GuestDiskSource::File(path) | GuestDiskSource::Block(path) => {
            match host.identify(path.as_str()) {
                Ok(identity) => match identity.kind {
                    Kind::Regular => on_file_system(run, volume, identity.dev),
                    Kind::Block => on_block(host, run, volume, identity.rdev),
                    Kind::Other => Placement::Unplaced,
                },
                Err(_) => Placement::Unplaced,
            }
        }
        GuestDiskSource::Network => Placement::OutsideRun,
        GuestDiskSource::PoolVolume { .. } | GuestDiskSource::Other => Placement::Unplaced,
    }
}

/// A file is on the volume when the file system that holds it is the one mounted at its place.
fn on_file_system(run: &VolumeOfRun, volume: &Volume, holds: Dev) -> Placement {
    match volume.fs {
        Some(fs) if fs == holds => Placement::OnRun(run.source.clone()),
        Some(_) => Placement::OutsideRun,
        None => Placement::Unplaced,
    }
}

/// A block device is the volume, or is made of it, only for a logical volume: for the other layers
/// nothing proves where a block device lives, and it is not taken for outside.
fn on_block<H: Host>(host: &H, run: &VolumeOfRun, volume: &Volume, device: Dev) -> Placement {
    let Some(node) = volume.node else {
        return Placement::Unplaced;
    };
    match reaches(host, device, node) {
        Reach::Yes => Placement::OnRun(run.source.clone()),
        Reach::No => Placement::OutsideRun,
        Reach::Unknown => Placement::Unplaced,
    }
}

#[cfg(test)]
mod tests;
