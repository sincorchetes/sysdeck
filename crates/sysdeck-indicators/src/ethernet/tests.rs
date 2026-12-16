use sysdeck_ethernet::indicator::Status;

use super::*;

#[test]
fn it_is_connected_when_a_wire_is_and_otherwise_unplugged() {
    assert_eq!(
        state_of(Some(Status { connected: true })),
        Some(State::Ethernet(Ethernet::Connected))
    );
    assert_eq!(
        state_of(Some(Status { connected: false })),
        Some(State::Ethernet(Ethernet::Unplugged))
    );
}

#[test]
fn with_no_wired_interface_there_is_nothing_to_show() {
    assert_eq!(state_of(None), None);
}
