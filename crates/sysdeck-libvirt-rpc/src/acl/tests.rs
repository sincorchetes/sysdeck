use std::collections::HashSet;

use super::*;
use crate::protocol::{self, table};

#[test]
fn permissions_become_the_actions_of_the_polkit_driver_of_libvirt() {
    assert_eq!(
        polkit_action("domain:start"),
        "org.libvirt.api.domain.start"
    );
    assert_eq!(
        polkit_action("domain:init_control"),
        "org.libvirt.api.domain.init-control"
    );
    assert_eq!(
        polkit_action("connect:search_domains"),
        "org.libvirt.api.connect.search-domains"
    );
}

#[test]
fn no_number_and_no_name_is_there_twice() {
    let rows: Vec<&Row> = table().collect();
    let numbers: HashSet<i32> = rows.iter().map(|r| r.number).collect();
    let names: HashSet<&str> = rows.iter().map(|r| r.name).collect();
    assert_eq!(numbers.len(), rows.len());
    assert_eq!(names.len(), rows.len());
}

#[test]
fn every_row_says_which_group_it_was_written_in() {
    for (group, count) in [("procedure", 4), ("read", 6), ("write", 8), ("guest", 2)] {
        assert_eq!(
            table().filter(|row| row.group == group).count(),
            count,
            "{group}"
        );
    }
    assert_eq!(table().count(), 20);
}

#[test]
fn what_changes_a_machine_always_asks_for_a_permission() {
    for row in table().filter(|row| row.group == "write") {
        assert!(!row.acl.is_empty(), "{}", row.name);
        assert!(
            row.acl.iter().all(|p| p.starts_with("domain:")),
            "{}",
            row.name
        );
    }
}

#[test]
fn what_each_change_asks_polkit() {
    let asked = |row: &Row| row.polkit_actions();
    let changes: Vec<(&str, Vec<String>)> = protocol::write::ROWS
        .iter()
        .map(|row| (row.name, asked(row)))
        .collect();
    let expected = [
        ("DOMAIN_REBOOT", "org.libvirt.api.domain.init-control"),
        ("DOMAIN_RESUME", "org.libvirt.api.domain.suspend"),
        ("DOMAIN_SET_AUTOSTART", "org.libvirt.api.domain.write"),
        ("DOMAIN_SUSPEND", "org.libvirt.api.domain.suspend"),
        ("DOMAIN_CREATE_WITH_FLAGS", "org.libvirt.api.domain.start"),
        ("DOMAIN_DESTROY_FLAGS", "org.libvirt.api.domain.stop"),
        (
            "DOMAIN_SHUTDOWN_FLAGS",
            "org.libvirt.api.domain.init-control",
        ),
        ("DOMAIN_OPEN_CONSOLE", "org.libvirt.api.domain.open-device"),
    ];
    assert_eq!(changes.len(), expected.len());
    for (name, action) in expected {
        let found = changes.iter().find(|(n, _)| *n == name).unwrap();
        assert_eq!(found.1, [action], "{name}");
    }
}

#[test]
fn the_connection_itself_is_not_checked_except_to_open_it() {
    let open = protocol::procedure::ROWS
        .iter()
        .find(|r| r.name == "CONNECT_OPEN")
        .unwrap();
    assert_eq!(open.polkit_actions(), ["org.libvirt.api.connect.getattr"]);
    let unchecked = protocol::procedure::ROWS
        .iter()
        .filter(|r| r.acl.is_empty())
        .count();
    assert_eq!(unchecked, 3);
}

#[test]
fn the_reads_ask_for_a_read_and_never_for_the_secrets() {
    for row in protocol::read::ROWS {
        assert!(
            !row.acl.iter().any(|p| p.contains("secure")),
            "{}",
            row.name
        );
    }
}

#[test]
fn freezing_and_thawing_ask_for_the_one_permission_of_libvirt() {
    let rows = protocol::guest::ROWS;
    assert_eq!(rows.len(), 2);
    for row in rows {
        // `fs_freeze` is also the permission of the thaw: libvirt has no `fs_thaw`.
        assert_eq!(
            row.polkit_actions(),
            ["org.libvirt.api.domain.fs-freeze"],
            "{}",
            row.name
        );
    }
    assert_eq!(
        (
            protocol::guest::DOMAIN_FSFREEZE,
            protocol::guest::DOMAIN_FSTHAW
        ),
        (335, 336)
    );
}
