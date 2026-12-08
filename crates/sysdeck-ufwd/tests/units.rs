//! What the sandbox of the two units, the polkit file and the code say must not drift apart.

use sysdeck_core::wire::{ACTION_UFW_MANAGE, ACTION_UFW_READ, UFW_USER};

const SERVICE: &str = include_str!("../../../packaging/systemd/sysdeck-ufwd.service.in");
const RUNNER: &str = include_str!("../../../packaging/systemd/sysdeck-ufw-run@.service.in");
const SOCKET: &str = include_str!("../../../packaging/systemd/sysdeck-ufw-run.socket");
const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

#[test]
fn the_service_holds_no_privilege() {
    assert!(has(SERVICE, "CapabilityBoundingSet="));
    assert!(has(SERVICE, &format!("User={UFW_USER}")));
    assert!(!SERVICE.contains("ReadWritePaths"));
}

#[test]
fn the_runner_cannot_reach_systemd_or_write_what_runs_at_boot() {
    assert!(has(
        RUNNER,
        "RestrictAddressFamilies=AF_NETLINK AF_INET AF_INET6"
    ));
    assert!(has(
        RUNNER,
        "CapabilityBoundingSet=CAP_NET_ADMIN CAP_NET_RAW"
    ));
    assert!(has(
        RUNNER,
        "ReadWritePaths=-/etc/ufw/user.rules -/etc/ufw/user6.rules -/run/ufw.lock -/run/xtables.lock"
    ));
}

#[test]
fn only_the_service_may_use_the_socket() {
    assert!(has(SOCKET, &format!("SocketGroup={UFW_USER}")));
    assert!(has(SOCKET, "SocketMode=0660"));
}

#[test]
fn the_actions_are_owned_by_the_service() {
    for id in [ACTION_UFW_READ, ACTION_UFW_MANAGE] {
        let declared = POLICY
            .split(&format!("<action id=\"{id}\">"))
            .nth(1)
            .and_then(|rest| rest.split("</action>").next())
            .expect("declared");
        assert!(declared.contains(&format!("unix-user:{UFW_USER}")), "{id}");
    }
}
