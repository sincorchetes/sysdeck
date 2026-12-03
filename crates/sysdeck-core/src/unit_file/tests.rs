use super::*;

fn service() -> ServiceSpec {
    ServiceSpec {
        name: "backup".into(),
        description: "Nightly backup".into(),
        command: "/usr/bin/rsync -a /home /mnt/backup".into(),
        kind: Kind::Oneshot,
        restart: Restart::No,
        working_dir: String::new(),
        target: Target::default(),
    }
}

#[test]
fn the_target_says_where_the_service_hangs_and_manual_has_no_install_section() {
    let mut spec = service();
    spec.target = Target::GraphicalSession;
    assert!(
        spec.render()
            .ends_with("[Install]\nWantedBy=graphical-session.target\n")
    );
    spec.target = Target::Manual;
    assert!(!spec.render().contains("[Install]"));
    assert!(!NewUnit::Service(spec).installs());
}

fn timer() -> TimerSpec {
    TimerSpec {
        name: "backup".into(),
        activates: String::new(),
        when: When::Calendar("*-*-* 03:00:00".into()),
        persistent: true,
    }
}

#[test]
fn a_service_is_a_file_for_the_users_own_manager() {
    let text = service().render();
    assert_eq!(
        text,
        "[Unit]\nDescription=Nightly backup\n\n[Service]\nType=oneshot\nExecStart=/usr/bin/rsync -a /home /mnt/backup\n\n[Install]\nWantedBy=default.target\n"
    );
    let mut daemon = service();
    daemon.kind = Kind::Simple;
    daemon.restart = Restart::OnFailure;
    daemon.working_dir = "/srv/app".into();
    let text = daemon.render();
    assert!(text.contains("Type=simple\n") && text.contains("Restart=on-failure\n"));
    assert!(text.contains("WorkingDirectory=/srv/app\n"));
    assert_eq!(daemon.file_name(), "backup.service");
}

#[test]
fn a_value_that_could_add_a_line_to_the_file_is_refused() {
    let mut bad = service();
    bad.description = "x\nExecStartPre=/bin/evil".into();
    assert_eq!(bad.check(), Err(SpecError::Description));
    let mut bad = service();
    bad.command = "/bin/true\nExecStartPost=/bin/evil".into();
    assert_eq!(bad.check(), Err(SpecError::Command));
    let mut bad = service();
    bad.working_dir = "/srv\n[Install]".into();
    assert_eq!(bad.check(), Err(SpecError::WorkingDir));
}

#[test]
fn names_and_commands_must_be_plain_and_full_paths() {
    assert!(service().check().is_ok());
    for name in ["", ".hidden", "a b", "../x", "a/b", &"a".repeat(65)] {
        let mut bad = service();
        bad.name = name.into();
        assert_eq!(bad.check(), Err(SpecError::Name), "{name:?}");
    }
    for command in ["", "rsync -a", "relative/path", "/usr/../bin/x", "   "] {
        let mut bad = service();
        bad.command = command.into();
        assert_eq!(bad.check(), Err(SpecError::Command), "{command:?}");
    }
    let mut bad = service();
    bad.working_dir = "relative".into();
    assert_eq!(bad.check(), Err(SpecError::WorkingDir));
}

#[test]
fn a_timer_starts_the_service_of_its_name_unless_told_another() {
    let text = timer().render();
    assert_eq!(
        text,
        "[Unit]\nDescription=Timer for backup.service\n\n[Timer]\nOnCalendar=*-*-* 03:00:00\nPersistent=true\nUnit=backup.service\n\n[Install]\nWantedBy=timers.target\n"
    );
    let mut other = timer();
    other.activates = "clean.service".into();
    assert_eq!(other.service(), "clean.service");
    assert!(other.render().contains("Unit=clean.service\n"));
    assert_eq!(timer().file_name(), "backup.timer");
}

#[test]
fn timers_of_the_three_kinds_say_what_each_means() {
    let mut boot = timer();
    boot.when = When::AfterBoot("15min".into());
    boot.persistent = true;
    let text = boot.render();
    assert!(
        text.contains("OnBootSec=15min\n") && !text.contains("Persistent"),
        "{text}"
    );
    let mut every = timer();
    every.when = When::Every("1h".into());
    let text = every.render();
    assert!(
        text.contains("OnUnitActiveSec=1h\n") && text.contains("OnBootSec=1min\n"),
        "{text}"
    );
}

#[test]
fn a_time_must_be_one_systemd_takes_and_the_service_a_name() {
    for good in [
        "daily",
        "Mon,Tue *-*-* 08:00:00",
        "*-*-01 00:00",
        "weekly",
        "Mon..Fri 07:30",
    ] {
        let mut ok = timer();
        ok.when = When::Calendar(good.into());
        assert_eq!(ok.check(), Ok(()), "{good}");
    }
    for bad in [
        "",
        "   ",
        "daily\nUnit=x",
        "$(reboot)",
        "blabla",
        "25:00",
        &"d".repeat(101),
    ] {
        let mut no = timer();
        no.when = When::Calendar(bad.into());
        assert_eq!(no.check(), Err(SpecError::Calendar), "{bad:?}");
    }
    for bad in ["", "soon", "1h\n", "-5min", "5 parsecs"] {
        let mut no = timer();
        no.when = When::Every(bad.into());
        assert_eq!(no.check(), Err(SpecError::Span), "{bad:?}");
    }
    let mut boot = timer();
    boot.when = When::AfterBoot("1h 30min".into());
    assert_eq!(boot.check(), Ok(()));
    let mut no = timer();
    no.activates = "../x.service".into();
    assert_eq!(no.check(), Err(SpecError::Activates));
    no.activates = "x.timer".into();
    assert_eq!(no.check(), Err(SpecError::Activates));
}

#[test]
fn the_program_of_a_command_is_its_first_word_without_the_signs_before_it() {
    let mut spec = service();
    for (command, program) in [
        ("/bin/true", "/bin/true"),
        ("-/bin/true --x", "/bin/true"),
        ("@+/usr/bin/x arg", "/usr/bin/x"),
    ] {
        spec.command = command.into();
        assert_eq!(spec.program(), program);
        assert_eq!(spec.check(), Ok(()), "{command}");
    }
}

#[test]
fn quotes_in_a_command_must_close() {
    let mut spec = service();
    for good in [
        "/bin/sh -c 'echo hi'",
        "/bin/echo \"it's fine\"",
        "/bin/echo \\\"escaped",
        "/bin/echo plain",
    ] {
        spec.command = good.into();
        assert_eq!(spec.check(), Ok(()), "{good}");
    }
    for bad in [
        "/bin/sh -c 'echo hi",
        "/bin/echo \"open",
        "/bin/echo ends\\",
    ] {
        spec.command = bad.into();
        assert_eq!(spec.check(), Err(SpecError::CommandQuotes), "{bad}");
    }
}
