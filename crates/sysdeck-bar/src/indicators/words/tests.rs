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
