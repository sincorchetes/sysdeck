//! The polkit actions file, the NixOS module and the ids and users in the code must not
//! drift apart.

use sysdeck_core::wire::{
    ACTION_FIREWALL_READ, ACTION_PROCESSES_LIST_ALL, ACTION_PROCESSES_SIGNAL, DAEMON_USER,
    SIGNALS_USER,
};

const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");
const NIX_MODULE: &str = include_str!("../../../nix/module.nix");

/// The part of the policy that belongs to one action.
fn action(id: &str) -> &'static str {
    let start = POLICY
        .find(&format!("<action id=\"{id}\">"))
        .unwrap_or_else(|| panic!("{id} is not in the policy file"));
    let rest = &POLICY[start..];
    &rest[..rest.find("</action>").expect("the action is closed")]
}

fn owner(user: &str) -> String {
    format!("<annotate key=\"org.freedesktop.policykit.owner\">unix-user:{user}</annotate>")
}

fn defaults(declared: &str, value: &str) -> bool {
    ["allow_any", "allow_inactive", "allow_active"]
        .iter()
        .all(|who| declared.contains(&format!("<{who}>{value}</{who}>")))
}

#[test]
fn every_action_the_code_uses_is_declared() {
    for id in [
        ACTION_FIREWALL_READ,
        ACTION_PROCESSES_LIST_ALL,
        ACTION_PROCESSES_SIGNAL,
    ] {
        action(id);
    }
}

#[test]
fn reading_needs_an_administrator_and_remembers_it_for_a_while() {
    for id in [ACTION_FIREWALL_READ, ACTION_PROCESSES_LIST_ALL] {
        let declared = action(id);
        assert!(defaults(declared, "auth_admin_keep"), "{id}: {declared}");
    }
}

#[test]
fn signalling_asks_for_the_password_every_time() {
    let declared = action(ACTION_PROCESSES_SIGNAL);
    assert!(defaults(declared, "auth_admin"), "{declared}");
    assert!(!declared.contains("_keep"), "{declared}");
}

#[test]
fn every_declared_action_is_in_the_sysdeck_namespace() {
    for id in POLICY.split("<action id=\"").skip(1) {
        let id = id.split('"').next().unwrap();
        assert!(id.starts_with("org.sysdeck."), "{id}");
    }
}

/// Polkit refuses `CheckAuthorization` for another user's subject unless the caller is
/// root or an owner of the action, and every service asks about its callers. Each
/// action is owned by the one service that asks about it, and by no other.
#[test]
fn each_action_is_owned_by_the_service_that_asks_about_it() {
    let owners = [
        (ACTION_FIREWALL_READ, DAEMON_USER),
        (ACTION_PROCESSES_LIST_ALL, DAEMON_USER),
        (ACTION_PROCESSES_SIGNAL, SIGNALS_USER),
    ];
    for (id, user) in owners {
        let declared = action(id);
        assert!(declared.contains(&owner(user)), "{id}: {declared}");
        assert_eq!(declared.matches("policykit.owner").count(), 1, "{id}");
    }
}

#[test]
fn the_nixos_module_creates_the_users_the_actions_name() {
    for (name, user) in [("user", DAEMON_USER), ("signalsUser", SIGNALS_USER)] {
        assert!(
            NIX_MODULE.contains(&format!("{name} = \"{user}\";")),
            "nix/module.nix must set {name} = \"{user}\""
        );
    }
}

#[test]
fn only_the_signals_service_holds_the_capability_to_signal() {
    // Each service lists the one capability it needs; no other line may grant it.
    assert_eq!(
        NIX_MODULE.matches("\"CAP_KILL\"").count(),
        2,
        "bounding set and ambient"
    );
    assert_eq!(NIX_MODULE.matches("\"CAP_NET_ADMIN\"").count(), 2);
    assert!(
        NIX_MODULE.contains("CapabilityBoundingSet = [ \"CAP_KILL\" ];"),
        "the signals service has CAP_KILL and nothing else"
    );
}
