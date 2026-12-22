use super::*;

fn every_state() -> Vec<State> {
    vec![
        State::Wifi(Wifi::Off),
        State::Wifi(Wifi::Disconnected),
        State::Wifi(Wifi::Connected),
        State::Ethernet(Ethernet::Unplugged),
        State::Ethernet(Ethernet::Connected),
        State::Vpn(Vpn::Down),
        State::Vpn(Vpn::Up),
        State::Bluetooth(Bluetooth::Off),
        State::Bluetooth(Bluetooth::On),
        State::Bluetooth(Bluetooth::Connected),
        State::Sound(Sound::Muted),
        State::Sound(Sound::Level(40)),
        State::Record(Record::Idle),
        State::Record(Record::Recording),
        State::Printing(Printing::Queued(2)),
        State::Printing(Printing::Printing(1)),
        State::Printing(Printing::Attention),
        State::Printing(Printing::Failed(3)),
        State::Backups(Backups::Fine(Some(7200))),
        State::Backups(Backups::Fine(None)),
        State::Backups(Backups::Running),
        State::Backups(Backups::Late(2)),
        State::Backups(Backups::Away(1)),
        State::Backups(Backups::Failing(0)),
        State::Backups(Backups::Failing(3)),
        State::Backups(Backups::Integrity),
        State::Backups(Backups::Interrupted),
        State::Backups(Backups::Stale),
        State::Backups(Backups::Unknown),
    ]
}

#[test]
fn every_state_has_a_name_and_something_to_say_and_no_picture() {
    for state in every_state() {
        let tip = words(state);
        assert!(tip.picture.is_none());
        assert!(!tip.title.is_empty() && !tip.text.is_empty(), "{state:?}");
        assert!(
            !tip.title.contains("bar.") && !tip.text.contains("bar."),
            "{state:?}"
        );
    }
}

#[test]
fn what_one_indicator_says_in_each_state_is_different() {
    let wifi: Vec<_> = [Wifi::Off, Wifi::Disconnected, Wifi::Connected]
        .into_iter()
        .map(|state| words(State::Wifi(state)).text)
        .collect();
    assert_ne!(wifi[0], wifi[1]);
    assert_ne!(wifi[1], wifi[2]);
    let bluetooth: Vec<_> = [Bluetooth::Off, Bluetooth::On, Bluetooth::Connected]
        .into_iter()
        .map(|state| words(State::Bluetooth(state)).text)
        .collect();
    assert!(bluetooth[0] != bluetooth[1] && bluetooth[1] != bluetooth[2]);
}

#[test]
fn each_indicator_has_its_own_name() {
    let mut names: Vec<_> = [
        State::Wifi(Wifi::Off),
        State::Ethernet(Ethernet::Connected),
        State::Vpn(Vpn::Up),
        State::Bluetooth(Bluetooth::On),
        State::Sound(Sound::Muted),
        State::Record(Record::Idle),
    ]
    .into_iter()
    .map(|state| words(state).title)
    .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 6);
}

#[test]
fn the_volume_says_its_level() {
    assert!(words(State::Sound(Sound::Level(40))).text.contains("40"));
    assert!(words(State::Sound(Sound::Level(255))).text.contains("255"));
}

#[test]
fn printing_says_how_many_jobs_and_in_which_state() {
    rust_i18n::set_locale("en-US");
    assert_eq!(
        words(State::Printing(Printing::Queued(2))).text,
        "2 waiting"
    );
    assert_eq!(
        words(State::Printing(Printing::Printing(1))).text,
        "1 printing"
    );
    assert_eq!(words(State::Printing(Printing::Failed(3))).text, "3 failed");
    assert_eq!(
        words(State::Printing(Printing::Attention)).text,
        "A printer needs attention"
    );
    assert_eq!(
        words(State::Printing(Printing::Attention)).title,
        "Printing"
    );
}

#[test]
fn the_backups_say_how_long_ago_in_hours_and_then_in_days_and_how_many_need_a_look() {
    let said = |state: Backups| words(State::Backups(state)).text;
    rust_i18n::set_locale("en-US");
    assert_eq!(words(State::Backups(Backups::Running)).title, "Backups");
    assert_eq!(
        said(Backups::Fine(Some(0))),
        "Last backup less than an hour ago"
    );
    assert_eq!(
        said(Backups::Fine(Some(3599))),
        "Last backup less than an hour ago"
    );
    assert_eq!(said(Backups::Fine(Some(3600))), "Last backup 1 h ago");
    assert_eq!(
        said(Backups::Fine(Some(5 * 3600 + 59))),
        "Last backup 5 h ago"
    );
    assert_eq!(
        said(Backups::Fine(Some(2 * 86_400 - 1))),
        "Last backup 47 h ago"
    );
    assert_eq!(said(Backups::Fine(Some(2 * 86_400))), "Last backup 2 d ago");
    assert_eq!(
        said(Backups::Fine(Some(9 * 86_400 + 5))),
        "Last backup 9 d ago"
    );
    assert_eq!(said(Backups::Fine(None)), "No backup yet");
    assert_eq!(said(Backups::Running), "A backup is running");
    assert_eq!(said(Backups::Late(2)), "2 late");
    assert_eq!(said(Backups::Away(1)), "1 waiting for their disk");
    assert_eq!(said(Backups::Failing(3)), "3 failed");
    assert_eq!(said(Backups::Failing(0)), "A problem with the backups");
    assert_eq!(
        said(Backups::Integrity),
        "A check of the backups found a problem"
    );
    assert_eq!(
        said(Backups::Interrupted),
        "The last check of the backups was cut short"
    );
    assert_eq!(
        said(Backups::Stale),
        "The checks of the backups have not run for two weeks"
    );
    assert!(said(Backups::Unknown).starts_with("Not known"));
}

#[test]
fn the_backups_are_said_in_spanish_too_by_asking_the_catalog_and_not_changing_the_language() {
    // The language is the process's: another test reads it while this one runs.
    use rust_i18n::t;
    assert_eq!(
        t!("bar.tip_backups", locale = "es-ES"),
        "Copias de seguridad"
    );
    assert_eq!(
        t!("bar.state_backups_hours", locale = "es-ES", count = 5),
        "Última copia hace 5 h"
    );
    assert_eq!(
        t!("bar.state_backups_late", locale = "es-ES", count = 2),
        "2 atrasadas"
    );
}
