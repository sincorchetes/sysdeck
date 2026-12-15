use sysdeck_vpn::indicator::Entry;

use super::*;

fn view(vpns: Vec<Entry>) -> Option<View> {
    Some(View { vpns })
}

#[test]
fn it_is_up_when_any_vpn_is_and_otherwise_down() {
    let up = Entry::for_test("work", true, false);
    let down = Entry::for_test("home", false, false);
    assert_eq!(
        state_of(view(vec![down.clone(), up])),
        Some(State::Vpn(Vpn::Up))
    );
    assert_eq!(state_of(view(vec![down])), Some(State::Vpn(Vpn::Down)));
}

#[test]
fn with_no_vpn_saved_there_is_nothing_to_show() {
    assert_eq!(state_of(None), None);
}
