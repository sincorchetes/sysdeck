//! The service on the bus is not the user of the runs (M12 of `docs/design/security-audit.md`): what
//! listens on D-Bus reaches the socket of the runs and the one of the class that restores, and no
//! class that the runs ask. Every socket of the backups in `packaging/systemd` is read from the
//! folder, so one that is added later is judged too.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::Path;

use sysdeck_core::backups::{BACKUPS_CLASS_GROUP, BACKUPS_RUNS_USER, BACKUPS_USER};

const SERVICE: &str = include_str!("../../../packaging/systemd/sysdeck-backupd.service.in");
const CYCLE: &str = include_str!("../../../packaging/systemd/sysdeck-backup-cycle@.service.in");
const SCHEDULED: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-scheduled.service.in");
const SYSUSERS: &str = include_str!("../../../packaging/sysusers.conf");
const MODULE: &str = include_str!("../../../nix/backups-module.nix");

const CYCLE_SOCKET: &str = "sysdeck-backup-cycle.socket";
const RESTORE_SOCKET: &str = "sysdeck-backup-run-restore.socket";

fn value<'a>(unit: &'a str, key: &str) -> &'a str {
    let mut found = unit
        .lines()
        .filter_map(|l| l.strip_prefix(key)?.strip_prefix('='));
    let first = found.next().unwrap_or_else(|| panic!("no {key}"));
    assert_eq!(found.next(), None, "{key} is said once");
    first
}

/// The name and the text of every socket of the backups that is packaged.
fn sockets() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/systemd");
    let mut found: Vec<(String, String)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().unwrap();
            (name.starts_with("sysdeck-backup-") && name.ends_with(".socket"))
                .then(|| (name, std::fs::read_to_string(entry.path()).unwrap()))
        })
        .collect();
    found.sort();
    found
}

/// The groups a user is in, as `sysusers.conf` makes them: its own, and each `m` line.
fn groups_of(user: &str) -> BTreeSet<&'static str> {
    let fields = |line: &'static str| line.split_whitespace().collect::<Vec<_>>();
    let own = SYSUSERS
        .lines()
        .map(fields)
        .find(|f| f.len() >= 2 && f[0] == "u" && f[1] == user)
        .unwrap_or_else(|| panic!("no user {user}"))[1];
    let joined = SYSUSERS
        .lines()
        .map(fields)
        .filter(|f| f.len() == 3 && f[0] == "m" && f[1] == user)
        .map(|f| f[2]);
    std::iter::once(own).chain(joined).collect()
}

/// Whether `user` may connect to the socket: as its owner, through one of its groups, or as anyone.
fn reaches(user: &str, socket: &str) -> bool {
    let mode = u32::from_str_radix(value(socket, "SocketMode"), 8).unwrap();
    let may = |shift: u32| (mode >> shift) & 0o6 == 0o6;
    (value(socket, "SocketUser") == user && may(6))
        || (groups_of(user).contains(value(socket, "SocketGroup")) && may(3))
        || may(0)
}

fn reached_by(user: &str) -> BTreeSet<String> {
    sockets()
        .into_iter()
        .filter(|(_, text)| reaches(user, text))
        .map(|(name, _)| name)
        .collect()
}

#[test]
fn the_service_on_the_bus_is_not_the_user_of_the_runs() {
    assert_ne!(BACKUPS_USER, BACKUPS_RUNS_USER);
    assert_eq!(value(SERVICE, "User"), BACKUPS_USER);
    assert_eq!(value(CYCLE, "User"), BACKUPS_RUNS_USER);
    assert_eq!(value(SCHEDULED, "User"), BACKUPS_RUNS_USER);
    for unit in [SERVICE, CYCLE, SCHEDULED] {
        assert!(
            !unit.contains("\nGroup=") && !unit.contains("SupplementaryGroups"),
            "a unit is in the groups of its user and in no other"
        );
    }
}

#[test]
fn the_service_reaches_the_runs_and_the_restore_and_no_class_that_the_runs_ask() {
    assert_eq!(sockets().len(), 10, "every socket of the backups is judged");
    let reached = reached_by(BACKUPS_USER);
    let wanted: BTreeSet<String> = [CYCLE_SOCKET, RESTORE_SOCKET]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(reached, wanted);
}

#[test]
fn the_runs_reach_every_socket_but_the_one_that_restores() {
    let all: BTreeSet<String> = sockets().into_iter().map(|(name, _)| name).collect();
    let mut wanted = all;
    assert!(wanted.remove(RESTORE_SOCKET));
    assert_eq!(reached_by(BACKUPS_RUNS_USER), wanted);
}

#[test]
fn no_socket_is_open_to_everyone_and_the_classes_have_a_group_of_their_own() {
    for (name, text) in sockets() {
        let mode = u32::from_str_radix(value(&text, "SocketMode"), 8).unwrap();
        assert_eq!(mode & 0o007, 0, "{name}");
        let class = name.starts_with("sysdeck-backup-run-") && name != RESTORE_SOCKET;
        if class {
            assert_eq!(value(&text, "SocketUser"), "root", "{name}");
            assert_eq!(value(&text, "SocketGroup"), BACKUPS_CLASS_GROUP, "{name}");
            assert_eq!(mode, 0o660, "{name}");
        }
    }
}

#[test]
fn the_groups_are_the_ones_the_split_needs_and_no_more() {
    assert_eq!(
        groups_of(BACKUPS_USER),
        BTreeSet::from([BACKUPS_USER, BACKUPS_RUNS_USER])
    );
    assert_eq!(
        groups_of(BACKUPS_RUNS_USER),
        BTreeSet::from([BACKUPS_RUNS_USER, BACKUPS_CLASS_GROUP])
    );
    assert!(
        SYSUSERS
            .lines()
            .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["g", BACKUPS_CLASS_GROUP, "-"])
    );
    let members: Vec<&str> = SYSUSERS
        .lines()
        .filter(|l| l.starts_with("m ") && l.ends_with(&format!(" {BACKUPS_CLASS_GROUP}")))
        .collect();
    assert_eq!(
        members.len(),
        1,
        "only the runs are in the group of the classes"
    );
}

#[test]
fn the_module_of_nixos_makes_the_same_users_and_groups() {
    for line in [
        format!("user = \"{BACKUPS_RUNS_USER}\";"),
        format!("serviceUser = \"{BACKUPS_USER}\";"),
        format!("classGroup = \"{BACKUPS_CLASS_GROUP}\";"),
        "users.users.${serviceUser}.extraGroups = [ user ];".to_owned(),
        "extraGroups = [ classGroup ];".to_owned(),
        "users.groups.${classGroup} = { };".to_owned(),
        "user = serviceUser;".to_owned(),
    ] {
        assert!(
            MODULE.lines().any(|l| l.trim() == line),
            "the module does not say: {line}"
        );
    }
}
