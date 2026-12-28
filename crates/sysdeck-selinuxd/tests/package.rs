//! The unit, the user and the polkit actions of the service, which must not drift from the code.

use sysdeck_core::wire::{ACTION_SELINUX_BOOLEAN, ACTION_SELINUX_MODE, SELINUX_NAME, SELINUX_USER};

#[test]
fn the_unit_and_the_actions_match_the_code() {
    let unit = include_str!("../../../packaging/systemd/sysdeck-selinuxd.service.in");
    for line in [
        format!("User={SELINUX_USER}"),
        format!("BusName={SELINUX_NAME}"),
        // It holds no capability: an empty bounding set.
        "CapabilityBoundingSet=".to_owned(),
        "ReadWritePaths=/sys/fs/selinux".to_owned(),
        // It has no work where SELinux does not rule: it does not start there.
        "ConditionSecurity=selinux".to_owned(),
    ] {
        assert!(unit.lines().any(|l| l == line), "{line}");
    }
    let gives = unit
        .lines()
        .any(|l| !l.starts_with('#') && (l.contains("AmbientCapabilities") || l.contains("CAP_")));
    assert!(!gives, "the service is given no capability");
    for policy in [
        include_str!("../../../packaging/apparmor/sysdeck-selinuxd"),
        include_str!("../../../packaging/selinux/sysdeck.te"),
    ] {
        let allowed = policy
            .lines()
            .any(|l| !l.trim_start().starts_with('#') && l.contains("mac_admin"));
        assert!(
            !allowed,
            "a policy still allows a capability that the unit does not give"
        );
    }
    let (before_service, _) = unit.split_once("[Service]").unwrap();
    assert!(
        before_service.contains("ConditionSecurity=selinux"),
        "a condition is read in [Unit] only"
    );
    let sysusers = include_str!("../../../packaging/sysusers.conf");
    assert!(
        sysusers
            .lines()
            .any(|l| l.starts_with(&format!("u {SELINUX_USER} ")))
    );
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    for action in [ACTION_SELINUX_MODE, ACTION_SELINUX_BOOLEAN] {
        let declared = policy
            .split(&format!("<action id=\"{action}\">"))
            .nth(1)
            .and_then(|rest| rest.split("</action>").next())
            .unwrap_or_else(|| panic!("{action} is not declared"));
        assert!(declared.contains(&format!("unix-user:{SELINUX_USER}")));
        assert!(
            declared.contains("<allow_active>auth_admin</allow_active>"),
            "the password is asked every time, never kept"
        );
    }
}
