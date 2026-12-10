use super::*;

#[test]
fn only_the_locker_we_start_may_lock() {
    assert!(ClientState::locker().may_lock());
    assert!(!ClientState::default().may_lock());
}
