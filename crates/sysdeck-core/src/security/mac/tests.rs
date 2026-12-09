use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use super::*;

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub(super) struct Tree(PathBuf);

impl Tree {
    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

pub(super) fn tree(files: &[(&str, &str)]) -> Tree {
    let root = std::env::temp_dir().join(format!(
        "sysdeck-mac-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    for (name, text) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    Tree(root)
}

#[test]
fn a_machine_with_neither_has_none() {
    let root = tree(&[("sys/kernel/security/lsm", "capability,yama")]);
    assert_eq!(detect(root.path()), Mac::None);
    assert_eq!(detect(Path::new("/nonexistent")), Mac::None);
}

#[test]
fn selinux_is_told_enforcing_or_permissive() {
    let lsm = ("sys/kernel/security/lsm", "lockdown,capability,selinux,bpf");
    let on = tree(&[lsm, ("sys/fs/selinux/enforce", "1")]);
    assert_eq!(detect(on.path()), Mac::SeLinux { enforcing: true });
    let off = tree(&[lsm, ("sys/fs/selinux/enforce", "0")]);
    assert_eq!(detect(off.path()), Mac::SeLinux { enforcing: false });
}

#[test]
fn apparmor_is_found_in_the_list() {
    let root = tree(&[("sys/kernel/security/lsm", "capability,landlock,apparmor")]);
    assert_eq!(detect(root.path()), Mac::AppArmor);
}

#[test]
fn the_label_of_a_process_is_read_clean_and_bounded() {
    let root = tree(&[("proc/42/attr/current", "system_u:system_r:sshd_t:s0\0\n")]);
    assert_eq!(
        label(root.path(), 42).as_deref(),
        Some("system_u:system_r:sshd_t:s0")
    );
    assert_eq!(label(root.path(), 43), None);
    let long = "a".repeat(10_000);
    let root = tree(&[("proc/7/attr/current", &long)]);
    assert!(label(root.path(), 7).unwrap().len() <= 256);
}

#[test]
fn selinux_confines_what_is_not_unconfined_and_only_when_enforcing() {
    let on = Mac::SeLinux { enforcing: true };
    assert_eq!(confined(on, "system_u:system_r:sshd_t:s0"), Some(true));
    assert_eq!(
        confined(on, "system_u:system_r:unconfined_service_t:s0"),
        Some(false)
    );
    let permissive = Mac::SeLinux { enforcing: false };
    assert_eq!(
        confined(permissive, "system_u:system_r:sshd_t:s0"),
        Some(false)
    );
    assert_eq!(confined(on, "garbage"), None);
}

#[test]
fn apparmor_confines_only_a_profile_in_enforce_mode() {
    assert_eq!(confined(Mac::AppArmor, "/usr/bin/x (enforce)"), Some(true));
    assert_eq!(
        confined(Mac::AppArmor, "/usr/bin/x (complain)"),
        Some(false)
    );
    assert_eq!(confined(Mac::AppArmor, "unconfined"), Some(false));
}

#[test]
fn without_access_control_nothing_is_said() {
    assert_eq!(confined(Mac::None, "anything"), None);
}
