//! The profile of AppArmor of the unit lets the program open what it opens: the files it reads
//! before it serves (whether libvirt asks polkit, the volumes, the machines) and the socket of
//! libvirt. Without the files of libvirt it served nothing on Debian, however libvirt was set up
//! (seen in `packaging/vmtest`, check `libvirt`, 2026-12-31).

use std::path::Path;

use sysdeck_backup_guest_run::{LIBVIRT_CONFIG, LIBVIRT_FILES, Paths};
use sysdeck_libvirt_rpc::protocol::SYSTEM_SOCKET;

const PROFILE: &str = include_str!("../../../packaging/apparmor/sysdeck-backup-guest-run");

/// Whether the profile has the rule `path mode,` on a line of its own.
fn allows(path: &Path, mode: &str) -> bool {
    let rule = format!("{} {mode},", path.display());
    PROFILE.lines().any(|line| line.trim() == rule)
}

#[test]
fn it_may_read_the_configuration_of_libvirt() {
    for name in LIBVIRT_FILES {
        let file = Path::new(LIBVIRT_CONFIG).join(name);
        assert!(
            allows(&file, "r"),
            "the profile does not let it read {file:?}"
        );
    }
}

#[test]
fn it_may_read_the_volumes_and_the_machines() {
    let paths = Paths::system();
    for file in [&paths.volumes, &paths.guests] {
        assert!(
            allows(file, "r"),
            "the profile does not let it read {file:?}"
        );
    }
}

#[test]
fn it_may_talk_to_libvirt() {
    assert!(
        allows(Path::new(SYSTEM_SOCKET), "rw"),
        "the profile does not let it connect to {SYSTEM_SOCKET}"
    );
}
