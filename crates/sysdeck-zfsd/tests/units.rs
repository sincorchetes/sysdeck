//! What the sandbox of the two units, the polkit file and the code say must not drift apart.

use sysdeck_core::wire::{ACTION_ZFS_DESTROY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ, ZFS_USER};

const SERVICE: &str = include_str!("../../../packaging/systemd/sysdeck-zfsd.service.in");
const RUNNER: &str = include_str!("../../../packaging/systemd/sysdeck-zfs-run@.service.in");
const SOCKET: &str = include_str!("../../../packaging/systemd/sysdeck-zfs-run.socket");
const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

#[test]
fn the_service_holds_no_privilege() {
    assert!(has(SERVICE, "CapabilityBoundingSet="));
    assert!(has(SERVICE, &format!("User={ZFS_USER}")));
    assert!(has(SERVICE, "BusName=org.sysdeck.Zfs1"));
    assert!(!SERVICE.contains("ReadWritePaths"));
}

#[test]
fn the_runner_has_one_capability_and_cannot_reach_systemd_or_the_network() {
    assert!(has(RUNNER, "CapabilityBoundingSet=CAP_SYS_ADMIN"));
    assert!(has(RUNNER, "RestrictAddressFamilies=AF_NETLINK"));
    assert!(has(RUNNER, "IPAddressDeny=any"));
    assert!(has(RUNNER, "InaccessiblePaths=-/run/systemd -/run/dbus"));
    assert!(has(RUNNER, "SystemCallFilter=~kill pidfd_send_signal"));
}

#[test]
fn the_runner_reaches_only_zfs_and_the_disks_and_writes_nothing() {
    assert!(has(RUNNER, "DevicePolicy=closed"));
    assert!(has(RUNNER, "DeviceAllow=/dev/zfs rw"));
    assert!(has(RUNNER, "DeviceAllow=block-* rw"));
    assert!(has(RUNNER, "ProtectSystem=strict"));
    assert!(
        !RUNNER.contains("ReadWritePaths"),
        "/etc/zfs holds scripts that root runs"
    );
}

#[test]
fn only_the_service_may_use_the_socket() {
    assert!(has(SOCKET, &format!("SocketGroup={ZFS_USER}")));
    assert!(has(SOCKET, "SocketMode=0660"));
    assert!(has(SOCKET, "ListenStream=/run/sysdeck-zfs.sock"));
}

#[test]
fn the_actions_are_owned_by_the_service() {
    for id in [ACTION_ZFS_READ, ACTION_ZFS_MANAGE, ACTION_ZFS_DESTROY] {
        let declared = POLICY
            .split(&format!("<action id=\"{id}\">"))
            .nth(1)
            .and_then(|rest| rest.split("</action>").next())
            .expect("declared");
        assert!(declared.contains(&format!("unix-user:{ZFS_USER}")), "{id}");
        assert!(declared.contains("auth_admin_keep"), "{id}");
    }
}
