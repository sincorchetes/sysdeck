//! The things the binary does, each one with what it needs given to it: so that they are tried
//! with a fake libvirt and a folder of the test, and `main` is only the place where the real ones are
//! put in.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;

use sysdeck_backup_guest::DiskPin;
use sysdeck_libvirt::{DomainUuid, Hypervisor, XmlKind};
use sysdeck_machine_xml::guest_disks;

use crate::{
    asked::libvirt_asks_polkit,
    clock::SystemClock,
    files::{Paths, read_profile, read_volumes},
    host::Host,
    serve::{Served, Serving, serve},
    socket::{SocketWire, socket_owner},
    statedir::StateDir,
    sweep::sweep,
};

/// What the process says when it is over: it did what it was asked.
pub const DONE: u8 = 0;
/// It could not, or something is left frozen.
pub const FAILED: u8 = 1;
/// It was asked something that is not one of its things, or about a machine that is not there.
pub const REFUSED: u8 = 2;

/// One connection, to its end. Everything that is not the client's business is checked before a byte
/// is read: the socket is the unit's, its folder is root's, the folders of the unit are ours, and
/// libvirt is told to ask polkit about each call. Where it is not, the connection for writing is
/// the whole of libvirt, so nothing is served and libvirt is not even connected to. `sweep_now` is
/// not held back by it: it only thaws, and what a run left frozen must be thawed.
pub fn serve_one<H: Hypervisor + ?Sized, X: Host>(
    stream: UnixStream,
    paths: &Paths,
    libvirt: &H,
    host: &X,
) -> u8 {
    let Ok(expected_uid) = socket_owner(&paths.socket, paths.folder_owner) else {
        eprintln!("sysdeck-backup-guest-run: the socket of the unit is not one to trust");
        return FAILED;
    };
    let (Ok(runtime), Ok(state)) = (StateDir::open(&paths.runtime), StateDir::open(&paths.state))
    else {
        eprintln!("sysdeck-backup-guest-run: the folders of the unit are not ours to use");
        return FAILED;
    };
    if check_libvirt(paths.libvirt.as_deref()) != DONE {
        return REFUSED;
    }
    let Ok(mut wire) = SocketWire::new(stream) else {
        return FAILED;
    };
    let volumes = read_volumes(&paths.volumes);
    let profile = read_profile(&paths.guests);
    let with = Serving {
        libvirt,
        host,
        clock: &SystemClock::new(),
        runtime: &runtime,
        state: &state,
        volumes: &volumes,
        profile: profile.as_deref(),
        expected_uid,
    };
    let served = serve(&mut wire, &with);
    eprintln!("sysdeck-backup-guest-run: {served:?}");
    match served {
        Served::Gone => FAILED,
        _ => DONE,
    }
}

/// Whether the configuration of libvirt in `folder` says that polkit is asked about each call, and
/// why not in the journal; `None` is a unit that says so itself, and nothing is looked at.
pub fn check_libvirt(folder: Option<&Path>) -> u8 {
    match folder.map(libvirt_asks_polkit) {
        Some(Err(why)) => {
            eprintln!(
                "sysdeck-backup-guest-run: no guest is frozen: libvirt is not told to ask polkit \
                 about what is done to a machine ({why}), so this unit could do anything to any of \
                 them"
            );
            REFUSED
        }
        _ => DONE,
    }
}

/// Thaws what a dead run left frozen. **Idempotent and with no lock of its own**: two of them at once
/// at worst thaw a machine twice, and a lock that made one of them leave would leave the journal of a
/// run that died a moment after the other one looked.
pub fn sweep_now<H: Hypervisor + ?Sized>(paths: &Paths, libvirt: &H) -> u8 {
    let Ok(runtime) = StateDir::open(&paths.runtime) else {
        eprintln!("sysdeck-backup-guest-run: the folder of the unit is not ours to use");
        return FAILED;
    };
    let profile: Option<Vec<DomainUuid>> =
        read_profile(&paths.guests).map(|wanted| wanted.iter().map(|each| each.uuid).collect());
    match sweep(&runtime, libvirt, profile.as_deref()) {
        Ok(report) => {
            eprintln!("sysdeck-backup-guest-run: {report}");
            if report.clean() { DONE } else { FAILED }
        }
        Err(error) => {
            eprintln!("sysdeck-backup-guest-run: the sweep could not be made: {error:?}");
            FAILED
        }
    }
}

/// Prints the pin of the disks of a machine, as the profile wants it: 64 digits. Reads the **inactive**
/// XML (what is configured), takes no lock and writes nothing.
pub fn pin_of<H: Hypervisor + ?Sized>(libvirt: &H, uuid: DomainUuid, out: &mut impl Write) -> u8 {
    let xml = match libvirt.domain_xml(uuid, XmlKind::Inactive) {
        Ok(xml) => xml,
        Err(error) => {
            eprintln!("sysdeck-backup-guest-run: the machine could not be read: {error}");
            return REFUSED;
        }
    };
    let Ok(disks) = guest_disks(xml.as_str().as_bytes()) else {
        eprintln!("sysdeck-backup-guest-run: the disks of the machine could not be read");
        return REFUSED;
    };
    match writeln!(out, "{}", DiskPin::of(&disks)) {
        Ok(()) => DONE,
        Err(_) => FAILED,
    }
}

#[cfg(test)]
mod tests;
