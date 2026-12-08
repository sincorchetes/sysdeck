use super::*;

fn systemd() -> Firmware {
    Firmware {
        loader: Some("systemd-boot 262".into()),
        default: Some("old.conf".into()),
        cmdline_file: true,
        ..Firmware::default()
    }
}

fn grub() -> Firmware {
    Firmware {
        loader: Some("GRUB".into()),
        grub_command: Some("sudo update-grub"),
        ..Firmware::default()
    }
}

fn of(change: Change, firmware: &Firmware) -> Result<String, Refusal> {
    command(&change, firmware, false)
}

#[test]
fn systemd_boot_is_changed_with_bootctl() {
    let firmware = systemd();
    assert_eq!(
        of(Change::Default("nixos-1.conf".into()), &firmware).unwrap(),
        "sudo bootctl set-default nixos-1.conf"
    );
    assert_eq!(
        of(Change::ClearDefault, &firmware).unwrap(),
        "sudo bootctl set-default \"\""
    );
    assert_eq!(
        of(Change::Timeout("5".into()), &firmware).unwrap(),
        "sudo bootctl set-timeout 5"
    );
    assert!(
        of(Change::Edit, &firmware)
            .unwrap()
            .contains("kernel-install")
    );
}

#[test]
fn nothing_that_a_shell_would_read_is_written() {
    for id in ["", "a b", "x;reboot", "$(x)", "a'b", "-h", "a\nb"] {
        let got = of(Change::Default(id.into()), &systemd());
        assert_eq!(got, Err(Refusal::Entry), "{id:?}");
    }
    for seconds in ["", "-1", "601", "5; reboot"] {
        let got = of(Change::Timeout(seconds.into()), &systemd());
        assert_eq!(got, Err(Refusal::Timeout), "{seconds:?}");
    }
}

#[test]
fn grub_is_edited_and_regenerated_and_has_no_bootctl() {
    assert_eq!(
        of(Change::Edit, &grub()).unwrap(),
        "sudoedit /etc/default/grub && sudo update-grub"
    );
    assert_eq!(
        of(Change::Timeout("5".into()), &grub()),
        Err(Refusal::NotSystemdBoot)
    );
}

#[test]
fn a_parameters_file_is_never_made_from_nothing() {
    let firmware = Firmware {
        cmdline_file: false,
        ..systemd()
    };
    assert_eq!(of(Change::Edit, &firmware), Err(Refusal::NoWay));
}

#[test]
fn a_declarative_system_may_only_forget_a_default_set_by_hand() {
    for change in [
        Change::Default("a.conf".into()),
        Change::Timeout("5".into()),
        Change::Edit,
    ] {
        assert_eq!(
            command(&change, &systemd(), true),
            Err(Refusal::Declarative)
        );
    }
    assert!(command(&Change::ClearDefault, &systemd(), true).is_ok());
    let unset = Firmware {
        default: None,
        ..systemd()
    };
    assert_eq!(
        command(&Change::ClearDefault, &unset, true),
        Err(Refusal::NoDefault)
    );
}
