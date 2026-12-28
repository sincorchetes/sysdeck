#![allow(clippy::unwrap_used)]

use super::*;
use crate::record::confirm::tests::Stand;
use crate::record::tests::{Home, a_recorder_is_there, a_screen_is_there, compositor};
use sysdeck_monitors::capture;
use sysdeck_wm_tree::WindowId;

#[test]
fn a_request_is_taken_and_forgotten_whatever_comes_of_it() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    record::ask(&home.folders(), &Request::Pause).unwrap();
    stand.follow(&mut state, &home);
    assert_eq!(record::asked(&home.folders()), None);
    // Nothing asked is nothing done.
    stand.follow(&mut state, &home);
}

#[test]
fn a_request_to_stop_asks_the_recorder_that_is_going_on_to_stop() {
    let (mut state, display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    a_recorder_is_there(&mut state, &display);
    record::ask(&home.folders(), &Request::Stop).unwrap();
    stand.follow(&mut state, &home);
    assert!(capture::stop_asked(&home.folders()));
}

#[test]
fn a_request_to_stop_with_no_recording_asks_for_nothing() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    record::ask(&home.folders(), &Request::Stop).unwrap();
    stand.follow(&mut state, &home);
    assert!(!capture::stop_asked(&home.folders()));
}

#[test]
fn a_request_to_pause_pauses_only_a_recording_that_is_going_on() {
    let (mut state, display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    record::ask(&home.folders(), &Request::Pause).unwrap();
    stand.follow(&mut state, &home);
    assert!(!capture::paused(&home.folders()));
    a_recorder_is_there(&mut state, &display);
    record::ask(&home.folders(), &Request::Pause).unwrap();
    stand.follow(&mut state, &home);
    assert!(capture::paused(&home.folders()));
}

#[test]
fn a_request_for_a_part_is_a_question_and_the_user_does_not_drag_yet() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    a_screen_is_there(&mut state, "DP-9");
    record::ask(&home.folders(), &Request::Area { sound: true }).unwrap();
    stand.follow(&mut state, &home);
    assert_eq!(stand.words, ["record-area"]);
    assert_eq!(state.shot, None);
    assert!(state.pending_area.is_none());
}

#[test]
fn to_stop_and_to_pause_need_no_question() {
    let (mut state, display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    a_recorder_is_there(&mut state, &display);
    for request in [Request::Pause, Request::Stop] {
        record::ask(&home.folders(), &request).unwrap();
        stand.follow(&mut state, &home);
    }
    assert!(capture::paused(&home.folders()));
    assert!(capture::stop_asked(&home.folders()));
    assert!(stand.words.is_empty());
    assert_eq!(state.confirm.asking(), None);
}

#[test]
fn asking_to_begin_while_a_recording_goes_on_is_not_another_one_and_not_a_stop() {
    let (mut state, display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    a_recorder_is_there(&mut state, &display);
    let named = |text: &str| Some(text.to_owned());
    for request in [
        Request::Screen {
            sound: false,
            output: None,
        },
        Request::Screen {
            sound: false,
            output: named("DP-9"),
        },
        Request::Area { sound: true },
        Request::Window {
            sound: false,
            id: None,
        },
        Request::Window {
            sound: false,
            id: named("w1"),
        },
    ] {
        record::ask(&home.folders(), &request).unwrap();
        stand.follow(&mut state, &home);
    }
    assert!(stand.words.is_empty(), "nothing to ask about");
    assert_eq!(state.confirm.asking(), None);
    assert!(
        !capture::stop_asked(&home.folders()),
        "the keys would have stopped it"
    );
}

#[test]
fn a_window_is_not_recorded_when_there_is_none_to_record() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    record::ask(
        &home.folders(),
        &Request::Window {
            sound: false,
            id: None,
        },
    )
    .unwrap();
    stand.follow(&mut state, &home);
    assert!(stand.words.is_empty());
    assert_eq!(state.confirm.asking(), None);
}

#[test]
fn nothing_is_started_behind_the_lock_and_the_request_is_forgotten() {
    let (mut state, display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    a_screen_is_there(&mut state, "DP-9");
    a_recorder_is_there(&mut state, &display);
    state.lock_now();
    record::ask(&home.folders(), &Request::Stop).unwrap();
    stand.follow(&mut state, &home);
    assert_eq!(record::asked(&home.folders()), None);
    assert!(!capture::stop_asked(&home.folders()));
    // Nor is the user asked: the box would be behind the lock.
    state.recording = None;
    record::ask(&home.folders(), &Request::Area { sound: false }).unwrap();
    stand.follow(&mut state, &home);
    assert_eq!(record::asked(&home.folders()), None);
    assert!(stand.words.is_empty());
    assert_eq!(state.confirm.asking(), None);
}

#[test]
fn a_screen_that_is_not_there_is_not_recorded_and_the_request_is_forgotten() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    a_screen_is_there(&mut state, "DP-9");
    for name in ["HDMI-A-7", "DP-99", "dp-9"] {
        let request = Request::Screen {
            sound: false,
            output: Some(name.to_owned()),
        };
        record::ask(&home.folders(), &request).unwrap();
        stand.follow(&mut state, &home);
        assert_eq!(record::asked(&home.folders()), None, "{name}");
        assert!(stand.words.is_empty(), "{name}");
        assert_eq!(state.confirm.asking(), None, "{name}");
    }
    // The one that is there is asked about.
    let there = Request::Screen {
        sound: false,
        output: Some("DP-9".to_owned()),
    };
    record::ask(&home.folders(), &there).unwrap();
    stand.follow(&mut state, &home);
    assert_eq!(stand.words, ["record-screen"]);
}

#[test]
fn a_window_that_is_not_there_is_not_recorded_and_one_that_is_gets_past_the_check() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    let handle = state
        .toplevels
        .open(WindowId(5), "title".into(), "app".into());
    assert!(state.toplevels.has_identifier(&handle.identifier()));
    assert!(!state.toplevels.has_identifier("not-a-window"));
    assert!(!state.toplevels.has_identifier(""));
    let request = Request::Window {
        sound: false,
        id: Some("not-a-window".to_owned()),
    };
    record::ask(&home.folders(), &request).unwrap();
    stand.follow(&mut state, &home);
    assert!(stand.words.is_empty());
    assert_eq!(record::asked(&home.folders()), None);
    let there = Request::Window {
        sound: false,
        id: Some(handle.identifier()),
    };
    record::ask(&home.folders(), &there).unwrap();
    stand.follow(&mut state, &home);
    assert_eq!(stand.words, ["record-window"]);
}

#[test]
fn the_windows_are_told_in_the_order_they_were_opened_and_as_they_go() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let first = state
        .toplevels
        .open(WindowId(9), "nine".into(), "app".into());
    let second = state
        .toplevels
        .open(WindowId(2), "two\u{1b}[2J".into(), "app".into());
    state.tell_windows_in(&home.folders());
    let told = record::windows(&home.folders());
    let titles: Vec<_> = told.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(titles, ["two[2J", "nine"]);
    let identifiers: Vec<_> = told.iter().map(|w| w.id.clone()).collect();
    assert_eq!(identifiers, [second.identifier(), first.identifier()]);
    state.forget_window(WindowId(2));
    state.tell_windows_in(&home.folders());
    assert_eq!(record::windows(&home.folders()).len(), 1);
}

#[test]
fn what_is_not_a_request_is_forgotten_too_and_starts_nothing() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let mut stand = Stand::default();
    std::fs::create_dir_all(&home.folders().session).unwrap();
    for text in ["screen; reboot", "window @", "", "STOP", "screen @a b"] {
        std::fs::write(home.folders().record_request(), text).unwrap();
        stand.follow(&mut state, &home);
        assert!(!home.folders().record_request().exists(), "{text:?}");
        assert!(stand.words.is_empty(), "{text:?}");
    }
}
