//! The unit that freezes the libvirt guests, against the code that runs in it and the cycle that
//! asks it: the user, the socket, the folders, the polkit rule and what the Makefile installs.

use std::path::Path;

use sysdeck_backup_cycle::Paths as CyclePaths;
use sysdeck_backup_guest_run::Paths as GuestPaths;

const SOCKET: &str = include_str!("../../../packaging/systemd/sysdeck-backup-guest-run.socket");
const SERVICE: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-guest-run@.service.in");
const TMPFILES: &str = include_str!("../../../packaging/tmpfiles.conf");
const SYSUSERS: &str = include_str!("../../../packaging/sysusers.conf");
const MAKEFILE: &str = include_str!("../../../packaging/Makefile");
const RULES: &str = include_str!("../../../packaging/polkit-rules.js");
const GUEST_RULE: &str = include_str!("../../../packaging/polkit-backup-guest.rules.example");
const README: &str = include_str!("../../../packaging/README.md");

const USER: &str = "sysdeck-backup-guest";
const CLIENT: &str = "sysdeck-backup";

/// The lines of a unit, without comments and blanks, as `Key=value` pairs.
fn settings(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .collect()
}

fn value<'a>(all: &[(&'a str, &'a str)], key: &str) -> Vec<&'a str> {
    all.iter()
        .filter(|(each, _)| *each == key)
        .map(|(_, value)| *value)
        .collect()
}

fn has(all: &[(&str, &str)], key: &str, wanted: &str) -> bool {
    value(all, key) == [wanted]
}

fn show(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn the_socket_is_where_the_cycle_and_the_unit_look_for_it_and_is_the_client_alone() {
    let socket = settings(SOCKET);
    let (cycle, unit) = (CyclePaths::system(), GuestPaths::system());
    assert_eq!(
        cycle.guest_socket, unit.socket,
        "both sides name one socket"
    );
    assert!(has(&socket, "ListenStream", &show(&unit.socket)));
    // The owner of the socket is the one user the unit serves, and nobody else may connect.
    assert!(has(&socket, "SocketUser", CLIENT));
    assert!(has(&socket, "SocketMode", "0600"));
    assert!(has(&socket, "Accept", "yes"));
    assert!(has(&socket, "MaxConnections", "4"));
    assert_eq!(unit.folder_owner, 0, "the folder of the socket is root's");
}

#[test]
fn the_unit_runs_as_its_own_user_with_no_power_and_no_network() {
    let service = settings(SERVICE);
    assert!(has(&service, "User", USER));
    for (key, wanted) in [
        ("CapabilityBoundingSet", ""),
        ("NoNewPrivileges", "true"),
        ("PrivateNetwork", "true"),
        ("RestrictAddressFamilies", "AF_UNIX"),
        ("ProtectSystem", "strict"),
        ("ProtectHome", "true"),
        ("DevicePolicy", "closed"),
        ("MemoryDenyWriteExecute", "true"),
        ("UMask", "0077"),
        ("LimitCORE", "0"),
    ] {
        assert!(has(&service, key, wanted), "{key}={wanted}");
    }
    assert!(
        value(&service, "SupplementaryGroups").is_empty()
            && value(&service, "Group").is_empty()
            && !SERVICE.contains("libvirt\n"),
        "no group of libvirt: polkit alone judges it"
    );
}

#[test]
fn the_unit_does_not_hide_the_logical_volumes_it_has_to_place() {
    let service = settings(SERVICE);
    assert!(value(&service, "PrivateDevices").is_empty());
}

#[test]
fn the_connection_is_the_input_and_nothing_it_prints_goes_to_the_client() {
    let service = settings(SERVICE);
    assert!(has(&service, "StandardInput", "socket"));
    assert!(has(&service, "StandardOutput", "journal"));
    assert!(has(&service, "StandardError", "journal"));
    // The configuration of libvirt is looked at first, as root (`!`: a distribution may keep it for
    // root only), and the program that serves is told and does not look again.
    let [before] = value(&service, "ExecStartPre")[..] else {
        panic!("one ExecStartPre");
    };
    assert!(before.starts_with("!@LIBEXECDIR@/"), "{before}");
    assert!(
        before.ends_with("sysdeck-backup-guest-run check @LIBVIRT@"),
        "{before}"
    );
    let [start] = value(&service, "ExecStart")[..] else {
        panic!("one ExecStart");
    };
    assert!(
        start.ends_with("sysdeck-backup-guest-run serve libvirt-asks-polkit"),
        "{start}"
    );
    // What the Makefile puts there is nothing, unless whoever installs says otherwise: the
    // configuration of libvirt is then read.
    assert!(
        MAKEFILE
            .lines()
            .any(|line| line.trim_end() == "LIBVIRT    ?=")
    );
    assert!(MAKEFILE.contains("-e 's|@LIBVIRT@|$(LIBVIRT)|g'"));
}

#[test]
fn a_sweep_follows_every_end_and_does_not_make_the_unit_fail() {
    let service = settings(SERVICE);
    let stop = value(&service, "ExecStopPost");
    assert_eq!(stop.len(), 1);
    assert!(
        stop[0].starts_with('-') && stop[0].ends_with("sysdeck-backup-guest-run sweep"),
        "{}",
        stop[0]
    );
    assert!(
        has(&service, "RuntimeMaxSec", "300"),
        "a stuck instance is killed"
    );
    assert!(has(&service, "TimeoutStopSec", "120"));
}

#[test]
fn the_folders_are_the_ones_of_the_code_and_the_instances_do_not_take_them_from_each_other() {
    let unit = GuestPaths::system();
    let service = settings(SERVICE);
    let runtime = format!("d {} 0700 {USER} {USER} -", show(&unit.runtime));
    let fields = |line: &str| {
        line.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert!(
        TMPFILES.lines().any(|l| fields(l) == fields(&runtime)),
        "{runtime}"
    );
    assert!(has(&service, "ReadWritePaths", &show(&unit.runtime)));
    // The folder of the journals is made by tmpfiles: with `RuntimeDirectory=` every instance that
    // ends would take away the journals of the ones that are still running.
    assert!(value(&service, "RuntimeDirectory").is_empty());
    assert_eq!(
        unit.state,
        Path::new("/var/lib").join(value(&service, "StateDirectory")[0]),
        "the record is in the folder that the unit makes"
    );
    assert!(has(&service, "StateDirectoryMode", "0700"));
    assert!(
        SYSUSERS
            .lines()
            .any(|l| l.starts_with(&format!("u {USER} ")))
    );
    assert_eq!(unit.guests, CyclePaths::system().guests);
    assert_eq!(unit.volumes, CyclePaths::system().volumes);
}

#[test]
fn the_rules_that_are_installed_let_nobody_into_libvirt() {
    // What the connection to libvirt is worth is a setting of the machine: the package does not
    // decide it for whoever installs it.
    let code: String = RULES
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    assert!(!code.contains("libvirt"), "{code}");
    assert!(!code.contains(USER), "{code}");
    let installed: Vec<&str> = MAKEFILE
        .lines()
        .filter(|line| {
            line.contains("polkit-backup-guest.rules.example") && line.contains("install")
        })
        .collect();
    assert_eq!(installed.len(), 1, "{installed:?}");
    assert!(
        installed[0].contains("$(DATADIR)/doc/sysdeck/"),
        "{installed:?}"
    );
    assert!(!installed[0].contains("rules.d"), "{installed:?}");
}

#[test]
fn the_rule_to_copy_names_the_machines_and_says_what_libvirt_must_ask_first() {
    assert!(GUEST_RULE.contains("access_drivers = [ \"polkit\" ]"));
    let freeze = GUEST_RULE
        .split("org.libvirt.api.domain.fs-freeze")
        .nth(1)
        .expect("the freeze");
    let condition = freeze.split("return").next().unwrap_or_default();
    assert!(
        condition.contains("MACHINES.indexOf(action.lookup(\"domain_uuid\")) >= 0"),
        "{condition}"
    );
    // As it is shipped the list is empty: no machine until somebody writes one.
    let list = GUEST_RULE
        .split("var MACHINES = [")
        .nth(1)
        .and_then(|rest| rest.split("];").next())
        .expect("the list");
    assert!(
        list.lines()
            .all(|line| line.trim().is_empty() || line.trim().starts_with("//")),
        "{list}"
    );
}

#[test]
fn polkit_gives_the_unit_the_connection_and_the_freeze_and_nothing_else() {
    let rule = GUEST_RULE
        .split("polkit.addRule(")
        .find(|block| block.contains(&format!("\"{USER}\"")))
        .expect("a rule for the unit");
    let ids: Vec<&str> = rule
        .split('"')
        .filter(|text| text.starts_with("org."))
        .collect();
    assert_eq!(
        ids,
        [
            "org.libvirt.unix.manage",
            "org.libvirt.api.domain.fs-freeze"
        ]
    );
    assert!(
        rule.contains("subject.user != "),
        "it is judged by its user"
    );
    assert!(!rule.contains("isInGroup"), "and not by a group");
    assert_eq!(rule.matches("polkit.Result.YES").count(), 2);
    assert_eq!(
        rule.matches("polkit.Result.").count(),
        2,
        "never AUTH or NOT_AUTHORIZED"
    );
}

#[test]
fn the_makefile_builds_installs_and_removes_what_the_unit_is() {
    for text in [
        "-p sysdeck-backup-guest-run",
        "$(TARGET)/sysdeck-backup-guest-run",
        "systemd/sysdeck-backup-guest-run.socket",
        "systemd/sysdeck-backup-guest-run@.service.in",
        "sysdeck-backup-guest-run@.service",
        "sysdeck-backup-guest-run.socket",
    ] {
        assert!(MAKEFILE.contains(text), "{text}");
    }
    assert!(
        MAKEFILE
            .matches("sysdeck-backup-guest-run@.service")
            .count()
            >= 2,
        "installed and removed"
    );
    assert!(README.contains("sysdeck-backup-guest"));
}
