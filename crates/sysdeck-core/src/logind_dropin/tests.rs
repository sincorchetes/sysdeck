use super::*;

fn everything() -> Dropin {
    Dropin {
        lid: Some(Action::Suspend),
        lid_on_mains: Some(Action::Nothing),
        idle: Some((Action::PowerOff, 30)),
    }
}

#[test]
fn it_is_written_in_the_words_of_logind() {
    let text = everything().render();

    for line in [
        "[Login]",
        "HandleLidSwitch=suspend",
        "HandleLidSwitchExternalPower=ignore",
        "IdleAction=poweroff",
        "IdleActionSec=30min",
    ] {
        assert!(text.lines().any(|l| l == line), "{line} in {text}");
    }
}

#[test]
fn what_is_written_is_read_back() {
    for dropin in [everything(), Dropin::default()] {
        assert_eq!(Dropin::parse(&dropin.render()), dropin);
    }
}

#[test]
fn what_sysdeck_would_not_write_is_not_read() {
    let text = "HandleLidSwitch=kexec\nIdleAction=ignore\nIdleActionSec=30min\nFoo=bar\n";

    assert_eq!(Dropin::parse(text), Dropin::default());
}

#[test]
fn a_caller_gets_everything_right_or_nothing() {
    assert_eq!(
        Dropin::from_wire("suspend", "nothing", "power-off", 30),
        Some(everything())
    );
    assert_eq!(Dropin::from_wire("", "", "", 0), Some(Dropin::default()));
    for (lid, idle, minutes) in [
        ("reboot", "", 0),
        ("suspend\nIdleAction=poweroff", "", 0),
        ("", "suspend", 0),
        ("", "suspend", MAX_MINUTES + 1),
        ("", "nothing", 5),
        ("", "", 5),
    ] {
        assert_eq!(
            Dropin::from_wire(lid, "", idle, minutes),
            None,
            "{lid:?} {idle:?} {minutes}"
        );
    }
}
