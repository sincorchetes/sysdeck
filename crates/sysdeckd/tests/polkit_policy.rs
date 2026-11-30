//! The polkit actions file and the action ids in the code must not drift apart.

use sysdeck_core::wire::{ACTION_FIREWALL_READ, ACTION_PROCESSES_LIST_ALL, DAEMON_USER};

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

#[test]
fn every_action_the_code_uses_is_declared() {
    action(ACTION_FIREWALL_READ);
    action(ACTION_PROCESSES_LIST_ALL);
}

#[test]
fn an_action_needs_an_administrator_and_remembers_it_for_a_while() {
    let declared = action(ACTION_FIREWALL_READ);
    for who in ["allow_any", "allow_inactive", "allow_active"] {
        assert!(
            declared.contains(&format!("<{who}>auth_admin_keep</{who}>")),
            "{who} must be auth_admin_keep: {declared}"
        );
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
/// root or an owner of the action, and `sysdeckd` always asks about its callers.
#[test]
fn every_action_is_owned_by_the_user_the_daemon_runs_as() {
    let owner = format!(
        "<annotate key=\"org.freedesktop.policykit.owner\">unix-user:{DAEMON_USER}</annotate>"
    );
    for id in POLICY.split("<action id=\"").skip(1) {
        let action = id.split("</action>").next().unwrap();
        assert!(action.contains(&owner), "{action}");
    }
}

#[test]
fn the_nixos_module_creates_the_user_the_actions_name() {
    assert!(
        NIX_MODULE.contains(&format!("user = \"{DAEMON_USER}\";")),
        "nix/module.nix must run the service as {DAEMON_USER}"
    );
}
