//! What is seen of each machine of the profile right before a freeze: whether it runs, the pin of its
//! disks as they are configured, and where each disk that it writes is **now**. The plan is made of
//! this (`sysdeck-backup-guest`).
//!
//! The pin is of the **inactive** XML (what the administrator configured, which `pin <uuid>` prints);
//! the places are of the **live** one (libvirt writes there the file or the device of a disk that the
//! inactive one names as a volume of a pool, and a disk plugged in while the machine runs).

use sysdeck_backup_guest::{Disk, DiskPin, Placement, Seen, Wanted};
use sysdeck_libvirt::{DomainState, DomainUuid, HvError, Hypervisor, XmlKind};
use sysdeck_machine_xml::{GuestDisk, GuestDiskSource, guest_disks};

use crate::{
    host::Host,
    place::{VolumeOfRun, place_disks},
};

/// Libvirt could not say what the machines are: it is not there, it refused, it did not answer or
/// said something that is not a reply. **Nothing is known**, and the run does not go on as if it were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreachable(pub HvError);

/// What is seen of the machines that libvirt has. A machine that it does not have (or that was
/// undefined while it was being looked at) is not in the list, and the plan finds it `Missing`.
pub fn gather<H: Hypervisor + ?Sized, X: Host>(
    libvirt: &H,
    host: &X,
    volume: &VolumeOfRun,
    wanted: &[Wanted],
) -> Result<Vec<Seen>, Unreachable> {
    let mut seen = Vec::with_capacity(wanted.len());
    for machine in wanted {
        if let Some(one) = look(libvirt, host, volume, machine.uuid)? {
            seen.push(one);
        }
    }
    Ok(seen)
}

/// `None` if there is no such machine now.
fn look<H: Hypervisor + ?Sized, X: Host>(
    libvirt: &H,
    host: &X,
    volume: &VolumeOfRun,
    uuid: DomainUuid,
) -> Result<Option<Seen>, Unreachable> {
    let Some(info) = found(libvirt.domain(uuid))? else {
        return Ok(None);
    };
    if info.state() != DomainState::Running {
        // There is no guest to freeze: its disks are not looked at, and the plan does not ask.
        return Ok(Some(Seen {
            uuid,
            running: false,
            pin_now: DiskPin::of(&[]),
            disks: Vec::new(),
        }));
    }
    let Some(inactive) = found(libvirt.domain_xml(uuid, XmlKind::Inactive))? else {
        return Ok(None);
    };
    let Some(live) = found(libvirt.domain_xml(uuid, XmlKind::Live))? else {
        return Ok(None);
    };
    let configured = guest_disks(inactive.as_bytes());
    let running = guest_disks(live.as_bytes());
    let (Ok(configured), Ok(running)) = (configured, running) else {
        return Ok(Some(unreadable(uuid)));
    };
    Ok(Some(Seen {
        uuid,
        running: true,
        pin_now: DiskPin::of(&configured),
        disks: place_disks(host, volume, &running),
    }))
}

/// A machine whose XML cannot be read as disks (not well formed, or more than 64): **it is not what was
/// pinned** (the pin of one disk that nobody can name), and it writes somewhere that is not known.
fn unreadable(uuid: DomainUuid) -> Seen {
    let unknown = GuestDisk {
        source: GuestDiskSource::Other,
        writable: true,
    };
    Seen {
        uuid,
        running: true,
        pin_now: DiskPin::of(std::slice::from_ref(&unknown)),
        disks: vec![Disk {
            placement: Placement::Unplaced,
            writable: true,
        }],
    }
}

/// `Ok(None)` for a machine that is not there; any other failure is that nothing can be known.
fn found<T>(answer: Result<T, HvError>) -> Result<Option<T>, Unreachable> {
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(HvError::NotFound) => Ok(None),
        Err(other) => Err(Unreachable(other)),
    }
}

#[cfg(test)]
mod tests;
