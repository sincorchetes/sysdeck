//! What can be told about the access control of the machine without being root: which one runs, and
//! the few facts the kernel and the configuration give to every user.
//!
//! Part of the exception of `mac` (read only, unprivileged, 256 bytes a file, regular files only,
//! cleaned). The list of loaded AppArmor profiles and the mode of its module are root only, so they
//! are not read: the panel says so instead of guessing.

use std::path::Path;

use super::{Mac, detect, read};
use crate::units::clean;

/// The access control of the machine and what is known about it. Each fact is an id (the panel
/// translates it) and a value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub mac: Mac,
    /// The security modules of the kernel, as it lists them.
    pub modules: String,
    pub facts: Vec<(&'static str, String)>,
}

pub fn status(root: &Path) -> Status {
    let mac = detect(root);
    let modules = text(root, "sys/kernel/security/lsm").unwrap_or_default();
    let mut facts = Vec::new();
    match mac {
        Mac::None => {}
        Mac::SeLinux { .. } => selinux_facts(root, &mut facts),
        Mac::AppArmor => {
            push(
                &mut facts,
                "apparmor_enabled",
                text(root, "sys/module/apparmor/parameters/enabled"),
            );
        }
    }
    push(
        &mut facts,
        "own_label",
        text(root, "proc/self/attr/current"),
    );
    Status {
        mac,
        modules,
        facts,
    }
}

fn selinux_facts(root: &Path, facts: &mut Vec<(&'static str, String)>) {
    push(
        facts,
        "selinux_policy_version",
        text(root, "sys/fs/selinux/policyvers"),
    );
    let config = text_of(root, "etc/selinux/config").unwrap_or_default();
    push(
        facts,
        "selinux_configured_mode",
        setting(&config, "SELINUX"),
    );
    push(facts, "selinux_policy", setting(&config, "SELINUXTYPE"));
}

/// The value of `KEY=value` in a file of settings.
fn setting(config: &str, key: &str) -> Option<String> {
    config.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim().to_owned())
    })
}

fn push(facts: &mut Vec<(&'static str, String)>, id: &'static str, value: Option<String>) {
    if let Some(value) = value.map(|v| clean(v.trim())).filter(|v| !v.is_empty()) {
        facts.push((id, value));
    }
}

fn text(root: &Path, path: &str) -> Option<String> {
    text_of(root, path).map(|t| clean(t.trim()))
}

fn text_of(root: &Path, path: &str) -> Option<String> {
    read(&root.join(path))
}

#[cfg(test)]
mod tests {
    use super::{super::tests::tree, *};

    #[test]
    fn a_machine_with_apparmor_says_so_and_its_own_label() {
        let tree = tree(&[
            ("sys/kernel/security/lsm", "capability,apparmor\n"),
            ("sys/module/apparmor/parameters/enabled", "Y\n"),
            ("proc/self/attr/current", "unconfined\n"),
        ]);
        let status = status(tree.path());
        assert_eq!(status.mac, Mac::AppArmor);
        assert_eq!(status.modules, "capability,apparmor");
        assert_eq!(
            status.facts,
            [
                ("apparmor_enabled", "Y".to_owned()),
                ("own_label", "unconfined".to_owned())
            ]
        );
    }

    #[test]
    fn selinux_gives_its_policy_and_the_mode_it_is_configured_for() {
        let tree = tree(&[
            ("sys/kernel/security/lsm", "selinux\n"),
            ("sys/fs/selinux/enforce", "0"),
            ("sys/fs/selinux/policyvers", "33"),
            (
                "etc/selinux/config",
                "# comment\nSELINUX=enforcing\nSELINUXTYPE = targeted\n",
            ),
        ]);
        let status = status(tree.path());
        assert_eq!(status.mac, Mac::SeLinux { enforcing: false });
        let fact = |id| {
            status
                .facts
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(fact("selinux_policy_version"), Some("33"));
        assert_eq!(fact("selinux_configured_mode"), Some("enforcing"));
        assert_eq!(fact("selinux_policy"), Some("targeted"));
    }

    #[test]
    fn a_machine_with_neither_has_nothing_to_tell() {
        let tree = tree(&[("sys/kernel/security/lsm", "capability,yama\n")]);
        let status = status(tree.path());
        assert_eq!(status.mac, Mac::None);
        assert!(status.facts.is_empty());
    }

    #[test]
    fn what_is_missing_or_empty_is_left_out_and_text_is_cleaned() {
        let tree = tree(&[
            ("sys/kernel/security/lsm", "apparmor"),
            ("proc/self/attr/current", "evil\u{1b}[2J\n"),
        ]);
        let status = status(tree.path());
        assert!(status.facts.iter().all(|(id, _)| *id != "apparmor_enabled"));
        let label = status
            .facts
            .iter()
            .find(|(id, _)| *id == "own_label")
            .unwrap();
        assert!(!label.1.contains('\u{1b}'));
    }
}
