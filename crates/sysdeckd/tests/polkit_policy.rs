//! The polkit actions file, the NixOS module and the ids and users in the code must not
//! drift apart.

use sysdeck_core::wire::{
    ACTION_FIREWALL_READ, ACTION_PROCESSES_LIST_ALL, ACTION_PROCESSES_SET_PRIORITY,
    ACTION_PROCESSES_SIGNAL, DAEMON_USER, PRIORITY_USER, SIGNALS_USER,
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
        ACTION_PROCESSES_SET_PRIORITY,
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
fn acting_on_a_process_asks_for_the_password_every_time() {
    for id in [ACTION_PROCESSES_SIGNAL, ACTION_PROCESSES_SET_PRIORITY] {
        let declared = action(id);
        assert!(defaults(declared, "auth_admin"), "{id}: {declared}");
        assert!(!declared.contains("_keep"), "{id}: {declared}");
    }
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
        (ACTION_PROCESSES_SET_PRIORITY, PRIORITY_USER),
    ];
    for (id, user) in owners {
        let declared = action(id);
        assert!(declared.contains(&owner(user)), "{id}: {declared}");
        assert_eq!(declared.matches("policykit.owner").count(), 1, "{id}");
    }
}

#[test]
fn the_nixos_module_creates_the_users_the_actions_name() {
    for (name, user) in [
        ("user", DAEMON_USER),
        ("signalsUser", SIGNALS_USER),
        ("priorityUser", PRIORITY_USER),
    ] {
        assert!(
            NIX_MODULE.contains(&format!("{name} = \"{user}\";")),
            "nix/module.nix must set {name} = \"{user}\""
        );
    }
}

/// Each service lists the one capability it needs, in its bounding set and as ambient,
/// and no other line of the module may grant it: no service holds another's.
#[test]
fn each_capability_is_held_by_one_service_and_each_service_holds_only_its_own() {
    for capability in ["CAP_KILL", "CAP_SYS_NICE", "CAP_NET_ADMIN"] {
        assert_eq!(
            NIX_MODULE.matches(&format!("\"{capability}\"")).count(),
            2,
            "{capability}: bounding set and ambient"
        );
    }
    for capability in ["CAP_KILL", "CAP_SYS_NICE"] {
        assert!(
            NIX_MODULE.contains(&format!("CapabilityBoundingSet = [ \"{capability}\" ];")),
            "the service of {capability} has it and nothing else"
        );
    }
}
