#![allow(clippy::unwrap_used)]

use super::*;
use crate::record::tests::{Home, a_recorder_is_there, a_screen_is_there, compositor};
use crate::shot::Shot;
use sysdeck_monitors::capture;

#[test]
fn a_request_is_taken_and_forgotten_whatever_comes_of_it() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    record::ask(&home.folders(), Request::Pause).unwrap();
    state.follow_record_request_in(&home.folders());
    assert_eq!(record::asked(&home.folders()), None);
    // Nothing asked is nothing done.
    state.follow_record_request_in(&home.folders());
}

#[test]
fn a_request_to_stop_asks_the_recorder_that_is_going_on_to_stop() {
    let (mut state, display) = compositor();
    let home = Home::new();
    a_recorder_is_there(&mut state, &display);
    record::ask(&home.folders(), Request::Stop).unwrap();
    state.follow_record_request_in(&home.folders());
    assert!(capture::stop_asked(&home.folders()));
}

#[test]
fn a_request_to_stop_with_no_recording_asks_for_nothing() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    record::ask(&home.folders(), Request::Stop).unwrap();
    state.follow_record_request_in(&home.folders());
    assert!(!capture::stop_asked(&home.folders()));
}

#[test]
fn a_request_to_pause_pauses_only_a_recording_that_is_going_on() {
    let (mut state, display) = compositor();
    let home = Home::new();
    record::ask(&home.folders(), Request::Pause).unwrap();
    state.follow_record_request_in(&home.folders());
    assert!(!capture::paused(&home.folders()));
    a_recorder_is_there(&mut state, &display);
    record::ask(&home.folders(), Request::Pause).unwrap();
    state.follow_record_request_in(&home.folders());
    assert!(capture::paused(&home.folders()));
}

#[test]
fn a_request_for_a_part_lets_the_user_drag_like_the_key_does() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    a_screen_is_there(&mut state, "DP-9");
    record::ask(&home.folders(), Request::Area { sound: true }).unwrap();
    state.follow_record_request_in(&home.folders());
    assert_eq!(state.shot, Some(Shot::PickArea));
    assert!(state.pending_area.is_some());
}

#[test]
fn asking_to_begin_while_a_recording_goes_on_is_not_another_one_and_not_a_stop() {
    let (mut state, display) = compositor();
    let home = Home::new();
    a_recorder_is_there(&mut state, &display);
    for request in [
        Request::Screen { sound: false },
        Request::Area { sound: true },
        Request::Window { sound: false },
    ] {
        record::ask(&home.folders(), request).unwrap();
        state.follow_record_request_in(&home.folders());
    }
    assert_eq!(state.shot, None);
    assert!(state.pending_area.is_none());
    assert!(
        !capture::stop_asked(&home.folders()),
        "the keys would have stopped it"
    );
}

#[test]
fn a_window_is_not_recorded_when_there_is_none_to_record() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    record::ask(&home.folders(), Request::Window { sound: false }).unwrap();
    state.follow_record_request_in(&home.folders());
    assert!(state.recording.is_none());
}

#[test]
fn nothing_is_started_behind_the_lock_and_the_request_is_forgotten() {
    let (mut state, display) = compositor();
    let home = Home::new();
    a_screen_is_there(&mut state, "DP-9");
    a_recorder_is_there(&mut state, &display);
    state.lock_now();
    record::ask(&home.folders(), Request::Stop).unwrap();
    state.follow_record_request_in(&home.folders());
    assert_eq!(record::asked(&home.folders()), None);
    assert!(!capture::stop_asked(&home.folders()));
    state.pending_area = None;
    record::ask(&home.folders(), Request::Area { sound: false }).unwrap();
    state.follow_record_request_in(&home.folders());
    assert_eq!(state.shot, None);
}
