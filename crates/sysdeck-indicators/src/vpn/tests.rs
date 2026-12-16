use sysdeck_vpn::indicator::Status;

use super::*;

#[test]
fn it_is_up_when_any_vpn_is_and_otherwise_down() {
    assert_eq!(
        state_of(Some(Status { up: true })),
        Some(State::Vpn(Vpn::Up))
    );
    assert_eq!(
        state_of(Some(Status { up: false })),
        Some(State::Vpn(Vpn::Down))
    );
}

#[test]
fn with_no_vpn_saved_there_is_nothing_to_show() {
    assert_eq!(state_of(None), None);
}
