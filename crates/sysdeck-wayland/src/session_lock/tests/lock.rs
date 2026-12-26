// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The lock itself: what is told and when, and what cannot be done to it.

use super::*;

#[test]
fn locked_is_told_once_with_the_tag_of_the_lock() {
    let mut setup = setup(Reply::LockedTwice, &[]);
    let lock = setup.lock();
    setup.roundtrip();
    assert_eq!(setup.app.heard, ["locked lock"]);
    assert!(lock.is_locked());
}

#[test]
fn finished_is_told_once_and_a_locked_after_it_is_not_told() {
    let mut setup = setup(Reply::FinishedTwice, &[]);
    let _lock = setup.lock();
    setup.roundtrip();
    assert_eq!(setup.app.heard, ["finished lock"]);

    let mut setup = self::setup(Reply::FinishedThenLocked, &[]);
    let lock = setup.lock();
    setup.roundtrip();
    assert_eq!(setup.app.heard, ["finished lock"]);
    assert!(!lock.is_locked());
}

#[test]
fn locked_and_then_finished_are_both_told_in_order() {
    let mut setup = setup(Reply::LockedThenFinished, &[]);
    let _lock = setup.lock();
    setup.roundtrip();
    assert_eq!(setup.app.heard, ["locked lock", "finished lock"]);
}

#[test]
fn a_lock_that_is_not_locked_yet_is_not_unlocked_and_nothing_is_sent() {
    let mut setup = setup(Reply::Silent, &[]);
    let lock = setup.lock();
    setup.roundtrip();
    let lock = lock.unlock().expect_err("it is not locked");
    assert!(!lock.is_locked());
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::LockAsked]);
}

#[test]
fn a_locked_session_is_unlocked_by_asking() {
    let mut setup = setup(Reply::Locked, &[]);
    let lock = setup.lock();
    setup.roundtrip();
    assert!(lock.unlock().is_ok());
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::LockAsked, Told::Unlocked]);
}

#[test]
fn a_lock_that_was_finished_after_locked_is_unlocked_and_not_destroyed() {
    let mut setup = setup(Reply::LockedThenFinished, &[]);
    let lock = setup.lock();
    setup.roundtrip();
    assert!(lock.unlock().is_ok());
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::LockAsked, Told::Unlocked]);
}

#[test]
fn dropping_a_locked_lock_leaves_the_session_locked() {
    let mut setup = setup(Reply::Locked, &[]);
    let lock = setup.lock();
    // After `locked` was read: a lock dropped before it is read is taken back, and the compositor
    // may already have locked (the race that `Drop` documents).
    setup.roundtrip();
    drop(lock);
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::LockAsked]);
}

#[test]
fn a_lock_that_never_locked_is_destroyed_when_dropped() {
    for reply in [Reply::Silent, Reply::Finished] {
        let mut setup = setup(reply, &[]);
        drop(setup.lock());
        setup.roundtrip();
        assert_eq!(setup.told(), [Told::LockAsked, Told::LockDestroyed]);
    }
}

#[test]
fn dropping_the_manager_tells_the_compositor() {
    let mut setup = setup(Reply::Silent, &[]);
    drop(setup.state.take());
    setup.roundtrip();
    assert!(setup.told().contains(&Told::ManagerDestroyed));
}
