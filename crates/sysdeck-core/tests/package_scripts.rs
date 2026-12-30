//! The scripts of the packages start again, and stop, every service that the Makefile installs:
//! a service left out of a list keeps running the old program after an upgrade, and keeps
//! running after its program, its unit and its domain of SELinux were removed.

#![allow(clippy::expect_used)]

const MAKEFILE: &str = include_str!("../../../packaging/Makefile");
const DEB_POSTINST: &str = include_str!("../../../packaging/deb/postinst");
const DEB_PRERM: &str = include_str!("../../../packaging/deb/prerm");
const ARCH: &str = include_str!("../../../packaging/arch/sysdeck.install");
const RPM: &str = include_str!("../../../packaging/rpm/sysdeck.spec");

/// The units of the services, from `SERVICES` (`unit:bus name:user`, one for each line).
fn installed() -> Vec<String> {
    let mut lines = MAKEFILE
        .lines()
        .skip_while(|line| !line.starts_with("SERVICES ="));
    lines.next().expect("SERVICES in the Makefile");
    let mut units: Vec<String> = Vec::new();
    for line in lines {
        let entry = line.trim().trim_end_matches('\\').trim();
        let unit = entry.split(':').next().expect("a unit");
        units.push(format!("{unit}.service"));
        if !line.ends_with('\\') {
            break;
        }
    }
    units.sort();
    units
}

/// The services that each `command` of `script` names one by one, with the lines it is
/// continued on; patterns such as `sysdeck-zfs-run-*@*.service` are not names.
fn named_by<'a>(script: &'a str, command: &str) -> Vec<Vec<&'a str>> {
    let mut found = Vec::new();
    let mut lines = script.lines();
    while let Some(line) = lines.next() {
        let Some((_, rest)) = line.split_once(command) else {
            continue;
        };
        let mut words: Vec<&str> = rest.split_whitespace().collect();
        let mut continued = line.trim_end().ends_with('\\');
        while continued {
            let next = lines.next().expect("the line a command goes on to");
            words.extend(next.split_whitespace());
            continued = next.trim_end().ends_with('\\');
        }
        found.push(services_in(words));
    }
    found
}

fn services_in<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut services: Vec<&str> = words
        .into_iter()
        .filter(|word| word.ends_with(".service") && !word.contains(['*', '\'', '%']))
        .collect();
    services.sort_unstable();
    services
}

fn assert_every_service(lists: Vec<Vec<&str>>, what: &str) {
    assert!(!lists.is_empty(), "{what}: no such command");
    for list in lists {
        assert_eq!(list, installed(), "{what}");
    }
}

#[test]
fn the_makefile_installs_the_services_that_are_checked_here() {
    let units = installed();
    assert_eq!(units.len(), 15, "{units:?}");
    assert!(units.contains(&"sysdeck-backupd.service".to_owned()));
}

#[test]
fn an_upgrade_starts_every_running_service_again() {
    assert_every_service(
        named_by(DEB_POSTINST, "systemctl try-restart"),
        "deb postinst",
    );
    assert_every_service(named_by(ARCH, "systemctl try-restart"), "arch post_upgrade");
    assert_every_service(named_by(RPM, "%systemd_postun_with_restart"), "rpm %postun");
}

#[test]
fn a_removal_stops_every_service_and_every_socket() {
    for (package, script) in [("deb prerm", DEB_PRERM), ("arch pre_remove", ARCH)] {
        assert_every_service(named_by(script, "systemctl stop"), package);
        assert!(
            script.contains("systemctl stop 'sysdeck*.socket'"),
            "{package}"
        );
    }
}

/// Every service has a domain of its own, so every one is started again when the module of
/// SELinux comes, and stopped before it goes (`%post selinux`, `%preun selinux`).
#[test]
fn every_service_changes_domain_with_the_module_of_selinux() {
    assert_every_service(
        named_by(RPM, "%global sysdeck_domain_services"),
        "rpm sysdeck_domain_services",
    );
    for command in ["systemctl try-restart", "systemctl stop"] {
        let line = format!("{command} %{{sysdeck_domain_services}}");
        assert!(RPM.contains(&line), "{line}");
    }
}

#[test]
fn a_command_is_read_with_the_lines_it_goes_on_to() {
    let script = "a\n    systemctl stop 'x*.socket' one.service \\\n        two.service || :\nb\n";
    assert_eq!(
        named_by(script, "systemctl stop"),
        [vec!["one.service", "two.service"]]
    );
}
