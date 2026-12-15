use sysdeck_ethernet::indicator::Wire;

use super::*;

fn view(wires: Vec<Wire>) -> Option<View> {
    Some(View { wires })
}

#[test]
fn it_is_connected_when_any_wire_is_and_otherwise_unplugged() {
    let up = Wire::for_test("eth0", true, true, None);
    let down = Wire::for_test("eth1", false, false, None);
    assert_eq!(
        state_of(view(vec![down.clone(), up])),
        Some(State::Ethernet(Ethernet::Connected))
    );
    assert_eq!(
        state_of(view(vec![down])),
        Some(State::Ethernet(Ethernet::Unplugged))
    );
}

#[test]
fn with_no_wired_interface_there_is_nothing_to_show() {
    assert_eq!(state_of(None), None);
}
