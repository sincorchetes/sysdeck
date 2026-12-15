use sysdeck_bluetooth::indicator::Dev;

use super::*;

fn view(powered: bool, devices: Vec<Dev>) -> Option<View> {
    Some(View {
        powered,
        searching: false,
        discoverable: false,
        devices,
    })
}

#[test]
fn an_adapter_that_is_off_is_off_even_if_a_device_is_listed_as_connected() {
    let stale = Dev::for_test("buds", true, true, None);
    assert_eq!(
        state_of(view(false, vec![stale])),
        Some(State::Bluetooth(Bluetooth::Off))
    );
}

#[test]
fn an_adapter_that_is_on_is_connected_when_a_device_is() {
    let buds = Dev::for_test("buds", true, true, None);
    let speaker = Dev::for_test("speaker", true, false, None);
    assert_eq!(
        state_of(view(true, vec![speaker.clone(), buds])),
        Some(State::Bluetooth(Bluetooth::Connected))
    );
    assert_eq!(
        state_of(view(true, vec![speaker])),
        Some(State::Bluetooth(Bluetooth::On))
    );
    assert_eq!(
        state_of(view(true, vec![])),
        Some(State::Bluetooth(Bluetooth::On))
    );
}

#[test]
fn with_no_adapter_there_is_nothing_to_show() {
    assert_eq!(state_of(None), None);
}
