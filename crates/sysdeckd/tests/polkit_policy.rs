//! The polkit actions file, the NixOS module and the ids and users in the code must not
//! drift apart.

use sysdeck_core::wire::{
    ACTION_FIREWALL_READ, ACTION_PROCESSES_LIST_ALL, ACTION_PROCESSES_SET_PRIORITY,
    ACTION_PROCESSES_SIGNAL, DAEMON_USER, PRIORITY_USER, SIGNALS_USER,
};

use std::{
    fs,
    path::{Path, PathBuf},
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

/// The three services, with the user and the one capability each has.
const SERVICES: [(&str, &str, &str); 3] = [
    ("sysdeckd", DAEMON_USER, "CAP_NET_ADMIN"),
    ("sysdeck-signalsd", SIGNALS_USER, "CAP_KILL"),
    ("sysdeck-priorityd", PRIORITY_USER, "CAP_SYS_NICE"),
];

/// The folders of the unit templates. The NixOS module makes its units from the same files
/// (`nix/service-lib.nix`), so what a unit may do is written there, once.
const UNIT_FOLDERS: [&str; 3] = [
    "packaging/systemd",
    "packaging/login/units",
    "packaging/user",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every unit template: its file name and its text.
fn unit_templates() -> Vec<(String, String)> {
    UNIT_FOLDERS
        .iter()
        .flat_map(|folder| fs::read_dir(repository().join(folder)).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(&path).unwrap())
        })
        .collect()
}

fn template_of(unit: &str) -> String {
    let wanted = format!("{unit}.service.in");
    unit_templates()
        .into_iter()
        .find_map(|(name, text)| (name == wanted).then_some(text))
        .unwrap_or_else(|| panic!("no template for {unit}"))
}

/// The module makes each of the three services with the user that its actions name, and the
/// template of its unit runs it as that user.
#[test]
fn the_nixos_module_and_the_units_run_each_service_as_the_user_its_actions_name() {
    for (unit, user, _) in SERVICES {
        let declared = NIX_MODULE
            .split("serviceOf {")
            .find(|block| block.contains(&format!("unit = \"{unit}\";")))
            .and_then(|block| block.split("}))").next())
            .unwrap_or_else(|| panic!("nix/module.nix has no service {unit}"));
        assert!(
            declared.contains(&format!("user = \"{user}\";")),
            "{unit}: {declared}"
        );
        let template = template_of(unit);
        assert!(
            template.lines().any(|line| line == format!("User={user}")),
            "{unit}: the template runs it as {user}"
        );
    }
}

/// Each service has the one capability it needs, in its bounding set and as ambient, and
/// nothing else; and no other unit of ours holds `CAP_KILL` or `CAP_SYS_NICE`.
#[test]
fn each_capability_is_held_by_one_service_and_each_service_holds_only_its_own() {
    for (unit, _, capability) in SERVICES {
        let template = template_of(unit);
        for set in ["CapabilityBoundingSet", "AmbientCapabilities"] {
            let given: Vec<&str> = template
                .lines()
                .filter(|line| line.starts_with(&format!("{set}=")))
                .collect();
            assert_eq!(given, [format!("{set}={capability}")], "{unit}");
        }
    }
    for (unit, _, capability) in &SERVICES[1..] {
        let holders: Vec<String> = unit_templates()
            .into_iter()
            .filter(|(_, text)| text.contains(capability))
            .map(|(name, _)| name)
            .collect();
        assert_eq!(holders, [format!("{unit}.service.in")], "{capability}");
    }
}
