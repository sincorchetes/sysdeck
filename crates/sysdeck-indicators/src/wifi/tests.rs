use super::*;

fn view(radio: Radio, link: Link) -> Option<View> {
    Some(View {
        radio,
        link,
        networks: vec![],
    })
}

fn state(radio: Radio, link: Link) -> Option<State> {
    state_of(view(radio, link))
}

#[test]
fn a_radio_that_is_off_is_off_whatever_the_link_says() {
    for link in [Link::Connected, Link::Connecting, Link::Disconnected] {
        assert_eq!(state(Radio::Off, link), Some(State::Wifi(Wifi::Off)));
        assert_eq!(state(Radio::Blocked, link), Some(State::Wifi(Wifi::Off)));
    }
}

#[test]
fn a_radio_that_is_on_is_connected_only_when_the_link_is() {
    assert_eq!(
        state(Radio::On, Link::Connected),
        Some(State::Wifi(Wifi::Connected))
    );
    assert_eq!(
        state(Radio::On, Link::Connecting),
        Some(State::Wifi(Wifi::Disconnected))
    );
    assert_eq!(
        state(Radio::On, Link::Disconnected),
        Some(State::Wifi(Wifi::Disconnected))
    );
}

#[test]
fn with_no_interface_there_is_nothing_to_show() {
    assert_eq!(state_of(None), None);
}
