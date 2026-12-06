use std::{fs, path::PathBuf, sync::Arc};

use sysdeck_core::{
    dbus::UnitState,
    unit_file::{Kind, NewUnit, Restart, ServiceSpec, Target, TimerSpec, When},
};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    files::UnitDir,
    job::{Message, tests_support::Fake},
    model::Snapshot,
    panel::tests::service,
};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-nixos-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn spec() -> ServiceSpec {
    ServiceSpec {
        name: "sync".into(),
        description: "Sync my notes".into(),
        command: "/usr/bin/rsync -a /a /b".into(),
        kind: Kind::Simple,
        restart: Restart::OnFailure,
        working_dir: String::new(),
        target: Target::Default,
    }
}

fn panel_with(
    dir: &std::path::Path,
    entries: Vec<sysdeck_core::units::ServiceEntry>,
) -> ServicesPanel {
    let mut panel = ServicesPanel::with(Arc::new(Fake::default()));
    panel.dir = Some(UnitDir::at(dir));
    panel.declarative = true;
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot {
        services: entries,
        ..Snapshot::default()
    }))));
    panel
}

fn write(dir: &std::path::Path, unit: &NewUnit) {
    UnitDir::at(dir)
        .write(&unit.file_name(), &unit.render())
        .unwrap();
}

fn mine() -> Vec<sysdeck_core::units::ServiceEntry> {
    vec![service("sync.service", UnitState::Active, Some("enabled"))]
}

#[test]
fn a_service_the_panel_made_is_shown_as_a_user_service_with_its_timer() {
    let dir = scratch("both");
    write(&dir, &NewUnit::Service(spec()));
    write(
        &dir,
        &NewUnit::Timer(TimerSpec {
            name: "sync".into(),
            activates: String::new(),
            when: When::Calendar("daily".into()),
            persistent: true,
        }),
    );
    let text = panel_with(&dir, mine()).nixos().unwrap();
    assert!(text.contains("systemd.user.services.sync = {"), "{text}");
    assert!(text.contains("systemd.user.timers.sync = {"), "{text}");
    assert!(text.contains("OnCalendar = \"daily\""));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_timer_that_starts_another_service_is_not_attached() {
    let dir = scratch("other");
    write(&dir, &NewUnit::Service(spec()));
    write(
        &dir,
        &NewUnit::Timer(TimerSpec {
            name: "sync".into(),
            activates: "backup.service".into(),
            when: When::AfterBoot("5min".into()),
            persistent: false,
        }),
    );
    let text = panel_with(&dir, mine()).nixos().unwrap();
    assert!(!text.contains("timers"), "{text}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_was_edited_or_a_unit_of_the_system_has_nothing_to_show() {
    let dir = scratch("edited");
    let unit = NewUnit::Service(spec());
    UnitDir::at(&dir)
        .write(
            "sync.service",
            &format!("{}Environment=A=b\n", unit.render()),
        )
        .unwrap();
    assert_eq!(panel_with(&dir, mine()).nixos(), None, "edited by hand");
    let mut system = service("sshd.service", UnitState::Active, Some("enabled"));
    system.user = false;
    assert_eq!(
        panel_with(&dir, vec![system]).nixos(),
        None,
        "not the user's"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_machine_that_is_not_declarative_or_a_missing_file_has_nothing_to_show() {
    let dir = scratch("none");
    let mut panel = panel_with(&dir, mine());
    assert_eq!(panel.nixos(), None, "no file");
    write(&dir, &NewUnit::Service(spec()));
    assert!(panel.nixos().is_some());
    panel.declarative = false;
    assert_eq!(panel.nixos(), None);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_link_is_never_read() {
    let dir = scratch("link");
    fs::create_dir_all(&dir).unwrap();
    let real = dir.join("real");
    fs::write(&real, NewUnit::Service(spec()).render()).unwrap();
    std::os::unix::fs::symlink(&real, dir.join("sync.service")).unwrap();
    assert_eq!(panel_with(&dir, mine()).nixos(), None);
    let _ = fs::remove_dir_all(dir);
}
