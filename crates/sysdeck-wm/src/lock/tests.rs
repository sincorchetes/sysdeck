use super::*;

#[test]
fn only_the_locker_we_start_may_lock() {
    assert!(ClientState::locker().may_lock());
    assert!(!ClientState::default().may_lock());
}

fn compositor() -> State {
    crate::input::tests::compositor()
}

fn no_locker() -> OsString {
    OsString::from("/nonexistent/sysdeck-lock")
}

#[test]
fn a_locker_that_cannot_be_started_leaves_the_screen_locked_and_not_open() {
    let mut state = compositor();
    assert!(!state.lock.is_locked());

    state.lock_with(&no_locker());

    assert!(state.lock.is_locked());
    assert!(!state.lock.has_locker());
    // Asked again (the key that locks is the one that still works), it is tried again.
    state.lock_with(&no_locker());
    assert!(state.lock.is_locked());
}

#[test]
fn the_session_is_covered_once_every_screen_has_shown_a_locked_frame_locker_or_not() {
    let mut state = compositor();
    assert!(!state.lock.is_covered(), "not locked");
    state.lock_with(&no_locker());
    assert!(!state.lock.is_covered(), "no frame yet");

    let (one, two) = (OutputId(1), OutputId(2));
    state.lock.shown(one, &[one, two]);
    state.lock.shown(one, &[one, two]);
    assert!(!state.lock.is_covered(), "one screen of two, twice");
    assert_eq!(state.lock.seen, [one], "a screen is counted once");
    state.lock.shown(two, &[one, two]);
    assert!(state.lock.is_covered());
    assert!(state.lock.seen.is_empty());
}

#[test]
fn a_frame_shown_while_not_locked_covers_nothing() {
    let mut state = compositor();
    let one = OutputId(1);
    state.lock.shown(one, &[one]);
    assert!(!state.lock.is_covered());
    assert!(state.lock.seen.is_empty());
}

#[test]
fn locking_again_counts_the_frames_again() {
    let mut state = compositor();
    let one = OutputId(1);
    state.lock_now();
    state.lock.shown(one, &[one]);
    assert!(state.lock.is_covered());
    state.lock_now();
    assert!(!state.lock.is_covered());
}
