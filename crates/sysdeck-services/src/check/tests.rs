use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use sysdeck_core::{
    dbus::UnitState,
    unit_file::{Kind, Restart, ServiceSpec, TimerSpec, When},
    units::{ServiceEntry, TimerEntry},
};

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-check-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn service(command: &str, working_dir: &str) -> NewUnit {
    NewUnit::Service(ServiceSpec {
        name: "job".into(),
        description: "d".into(),
        command: command.into(),
        kind: Kind::Oneshot,
        restart: Restart::No,
        working_dir: working_dir.into(),
        target: Default::default(),
    })
}

fn timer(activates: &str) -> NewUnit {
    NewUnit::Timer(TimerSpec {
        name: "job".into(),
        activates: activates.into(),
        when: When::Calendar("daily".into()),
        persistent: true,
    })
}

fn listed(name: &str, user: bool) -> ServiceEntry {
    ServiceEntry {
        name: name.into(),
        description: String::new(),
        load: "loaded".into(),
        active: UnitState::Inactive,
        sub: "dead".into(),
        enabled: None,
        user,
    }
}

#[test]
fn the_program_must_be_a_file_that_can_be_run() {
    let dir = scratch("program");
    let units = UnitDir::at(&dir.join("units"));
    assert_eq!(host(&service("/bin/sh -c true", ""), &units), Ok(()));
    let missing = host(&service("/no/such/program", ""), &units).unwrap_err();
    assert_eq!(missing.field, Field::Command);
    let folder = host(&service(dir.to_str().unwrap(), ""), &units).unwrap_err();
    assert!(folder.text.contains("not a file"), "{}", folder.text);
    let plain = dir.join("data.txt");
    fs::write(&plain, "x").unwrap();
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o644)).unwrap();
    let not_run = host(&service(plain.to_str().unwrap(), ""), &units).unwrap_err();
    assert!(not_run.text.contains("cannot be run"), "{}", not_run.text);
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(host(&service(plain.to_str().unwrap(), ""), &units), Ok(()));
    assert_eq!(
        host(&service("-/no/such/but/ignored", ""), &units)
            .unwrap_err()
            .field,
        Field::Command
    );
    assert_eq!(
        host(&service("%h/bin/tool", ""), &units),
        Ok(()),
        "a specifier is systemd's to expand"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_working_directory_must_exist_and_a_file_of_that_name_must_not() {
    let dir = scratch("workdir");
    let units = UnitDir::at(&dir.join("units"));
    let missing = host(&service("/bin/sh", "/no/such/dir"), &units).unwrap_err();
    assert_eq!(missing.field, Field::WorkingDir);
    assert_eq!(
        host(&service("/bin/sh", dir.to_str().unwrap()), &units),
        Ok(())
    );
    units.write("job.service", "x").unwrap();
    let exists = host(&service("/bin/sh", ""), &units).unwrap_err();
    assert_eq!(exists.field, Field::Name);
    assert_eq!(
        host(&timer(""), &units),
        Ok(()),
        "job.timer is another file"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_name_that_systemd_already_lists_is_taken_and_a_timer_needs_a_service_of_the_users() {
    let snapshot = Snapshot {
        services: vec![
            listed("vendor.service", true),
            listed("sshd.service", false),
        ],
        timers: vec![TimerEntry {
            name: "old.timer".into(),
            activates: String::new(),
            next: None,
            last: None,
            user: true,
        }],
        ..Snapshot::default()
    };
    let shadow = NewUnit::Service(ServiceSpec {
        name: "vendor".into(),
        description: String::new(),
        command: "/bin/true".into(),
        kind: Kind::Oneshot,
        restart: Restart::No,
        working_dir: String::new(),
        target: Default::default(),
    });
    assert_eq!(against(&shadow, &snapshot).unwrap_err().field, Field::Name);
    assert_eq!(against(&service("/bin/true", ""), &snapshot), Ok(()));
    assert_eq!(against(&timer("vendor.service"), &snapshot), Ok(()));
    assert_eq!(
        against(&timer(""), &snapshot).unwrap_err().field,
        Field::Starts,
        "no job.service yet"
    );
    assert_eq!(
        against(&timer("sshd.service"), &snapshot)
            .unwrap_err()
            .field,
        Field::Starts,
        "the system's service is not the user's manager's"
    );
    let mut old = timer("vendor.service");
    if let NewUnit::Timer(spec) = &mut old {
        spec.name = "old".into();
    }
    assert_eq!(against(&old, &snapshot).unwrap_err().field, Field::Name);
}
