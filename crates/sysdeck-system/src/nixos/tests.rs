use super::*;

fn machine() -> Snapshot {
    Snapshot {
        declarative: true,
        host: Some(Host {
            hostname: "runtime".into(),
            static_name: "box".into(),
            ..Host::default()
        }),
        time: Some(Time {
            zone: "Europe/Madrid".into(),
            ntp: true,
            can_ntp: true,
            ..Time::default()
        }),
        locale: Some(Locale {
            lang: "en_US.UTF-8".into(),
            variables: vec!["LANG=en_US.UTF-8".into(), "LC_TIME=es_ES.UTF-8".into()],
            keymap: "es".into(),
            ..Locale::default()
        }),
        ..Snapshot::default()
    }
}

#[test]
fn what_the_machine_has_is_written_as_options() {
    let text = config(&machine()).unwrap();
    for line in [
        "networking.hostName = \"box\";",
        "time.timeZone = \"Europe/Madrid\";",
        "services.timesyncd.enable = true;",
        "i18n.defaultLocale = \"en_US.UTF-8\";",
        "i18n.extraLocaleSettings.LC_TIME = \"es_ES.UTF-8\";",
        "console.keyMap = \"es\";",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}\n{text}");
    }
    assert!(!text.contains("LANG ="), "LANG is the default locale");
}

#[test]
fn the_name_in_the_file_wins_over_the_one_the_kernel_has() {
    let mut snapshot = machine();
    snapshot.host.as_mut().unwrap().static_name.clear();
    assert!(config(&snapshot).unwrap().contains("\"runtime\""));
}

#[test]
fn a_machine_that_is_not_declarative_has_nothing_to_show() {
    let mut snapshot = machine();
    snapshot.declarative = false;
    assert_eq!(config(&snapshot), None);
}

#[test]
fn a_time_service_that_cannot_be_switched_is_not_written_and_a_local_clock_is() {
    let mut snapshot = machine();
    let time = snapshot.time.as_mut().unwrap();
    time.can_ntp = false;
    time.local_rtc = true;
    let text = config(&snapshot).unwrap();
    assert!(!text.contains("timesyncd"));
    assert!(text.contains("time.hardwareClockInLocalTime = true;"));
}

#[test]
fn what_the_checks_of_the_panel_refuse_is_not_written() {
    let mut snapshot = machine();
    snapshot.host.as_mut().unwrap().static_name = "bad name\"; evil = 1; \"".into();
    snapshot.time.as_mut().unwrap().zone = "../../etc/passwd".into();
    snapshot.locale.as_mut().unwrap().keymap = "x\ny".into();
    let text = config(&snapshot).unwrap();
    for refused in ["bad name", "passwd", "keyMap"] {
        assert!(!text.contains(refused), "{refused}\n{text}");
    }
}

#[test]
fn nothing_read_is_nothing_to_show() {
    let snapshot = Snapshot {
        declarative: true,
        ..Snapshot::default()
    };
    assert_eq!(config(&snapshot), None);
}
