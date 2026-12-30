//! The polkit file, the folders, the users and the Makefile against the code: what the units of
//! `units.rs` run as and where they write must be made, owned and installed as they assume.

use sysdeck_backup_cycle::Paths;
use sysdeck_core::backups::{
    ACTION_BACKUPS_READ, ACTION_BACKUPS_RUN, BACKUPS_NAME, BACKUPS_RUNS_USER, BACKUPS_USER,
};

const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");
const TMPFILES: &str = include_str!("../../../packaging/tmpfiles.conf");
const SYSUSERS: &str = include_str!("../../../packaging/sysusers.conf");
const MAKEFILE: &str = include_str!("../../../packaging/Makefile");

fn paths() -> Paths {
    Paths::system()
}

fn show(path: &std::path::Path) -> String {
    path.display().to_string()
}

fn declared(id: &str) -> &'static str {
    POLICY
        .split(&format!("<action id=\"{id}\">"))
        .nth(1)
        .and_then(|rest| rest.split("</action>").next())
        .unwrap_or_else(|| panic!("{id} is not in the policy file"))
}

#[test]
fn the_actions_are_owned_by_the_service_and_a_run_asks_less_of_who_is_at_the_machine() {
    for id in [ACTION_BACKUPS_READ, ACTION_BACKUPS_RUN] {
        assert!(
            declared(id).contains(&format!("unix-user:{BACKUPS_USER}")),
            "{id}"
        );
    }
    let read = declared(ACTION_BACKUPS_READ);
    for who in ["allow_any", "allow_inactive", "allow_active"] {
        assert!(
            read.contains(&format!("<{who}>auth_admin_keep</{who}>")),
            "read: {who}"
        );
    }
    let run = declared(ACTION_BACKUPS_RUN);
    assert!(run.contains("<allow_any>auth_admin_keep</allow_any>"));
    assert!(run.contains("<allow_inactive>auth_admin_keep</allow_inactive>"));
    assert!(
        run.contains("<allow_active>auth_self_keep</allow_active>"),
        "the person at the machine confirms who they are"
    );
}

#[test]
fn the_folders_the_users_and_the_makefile_say_what_the_code_and_the_units_say() {
    let p = paths();
    let state = format!(
        "d {} 0750 {BACKUPS_RUNS_USER} {BACKUPS_RUNS_USER} -",
        show(&p.state_dir)
    );
    let mounts = format!("d {} 0700 root root -", show(&p.mount_root));
    let fields = |line: &str| {
        line.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let listed = |wanted: &str| TMPFILES.lines().any(|l| fields(l) == fields(wanted));
    assert!(listed(&state), "{state}");
    assert!(listed(&mounts), "{mounts}");
    assert!(
        !p.mount_root.starts_with(&p.state_dir),
        "root without CAP_DAC_OVERRIDE cannot enter a folder of another user"
    );
    assert!(
        SYSUSERS
            .lines()
            .any(|l| l.starts_with(&format!("u {BACKUPS_USER} ")))
    );
    assert!(
        MAKEFILE.lines().any(|l| l
            .trim()
            .starts_with(&format!("sysdeck-backupd:{BACKUPS_NAME}:{BACKUPS_USER}"))),
        "the service is installed with its bus name and its user"
    );
    for unit in [
        "sysdeck-backup-run-snapshot",
        "sysdeck-backup-run-mount",
        "sysdeck-backup-cycle",
    ] {
        assert!(
            MAKEFILE.contains(unit) || MAKEFILE.contains("BACKUP_CLASSES"),
            "{unit}"
        );
    }
    assert!(MAKEFILE.contains("sysdeck-backup-run") && MAKEFILE.contains("sysdeck-backup-cycle"));
    assert_eq!(p.volumes.to_str(), Some("/etc/sysdeck/backup-volumes"));
}

#[test]
fn restoring_asks_an_administrator_whoever_is_at_the_machine() {
    use sysdeck_core::backups::ACTION_BACKUPS_RESTORE;
    let restore = declared(ACTION_BACKUPS_RESTORE);
    assert!(restore.contains(&format!("unix-user:{BACKUPS_USER}")));
    // Each time: a kept authorization would cover any path (finding A-27).
    for who in ["allow_any", "allow_inactive", "allow_active"] {
        assert!(
            restore.contains(&format!("<{who}>auth_admin</{who}>")),
            "restore: {who}: what a backup holds is what an administrator may see, each time"
        );
    }
}
