//! What happens to a question between the asking and the answer: the lock, its time, what
//! changed meanwhile, and the program that asks.

#![allow(clippy::unwrap_used)]

use std::io::Write;

use sysdeck_compositor::reexports::wayland_server::Display;
use sysdeck_monitors::capture;
use sysdeck_wm_tree::WindowId;

use super::tests::{SCREEN, Stand};
use super::*;
use crate::record::tests::{Home, a_recorder_is_there, a_screen_is_there, compositor};

fn ready() -> (State, Display<State>, Home, Stand) {
    let (mut state, display) = compositor();
    let home = Home::new();
    a_screen_is_there(&mut state, "DP-9");
    capture::ask_stop(&home.folders()).unwrap();
    (state, display, home, Stand::default())
}

fn recorder_started(home: &Home) -> bool {
    !capture::stop_asked(&home.folders())
}

/// Whether a write of the box of the first question fails within two seconds.
fn nobody_reads_the_answer(stand: &Stand) -> bool {
    (0..200).any(|_| {
        let failed = stand.writes(0, b"y").is_err();
        if !failed {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        failed
    })
}

/// Whether the program of the box was told to go: its connection was closed.
fn gone(display: &mut Display<State>, state: &mut State, program: &Client) -> bool {
    display.dispatch_clients(state).unwrap();
    display.flush_clients().unwrap();
    program.get_data::<ClientState>().unwrap().is_gone()
}

#[test]
fn locking_the_screen_takes_the_question_away_and_a_yes_after_it_is_nothing() {
    let (mut state, mut display, home, mut stand) = ready();
    stand.connected = true;
    stand.asks(&mut state, &home, &SCREEN);
    let number = state.confirm.asking().unwrap();
    assert!(!gone(&mut display, &mut state, stand.program(0)));
    state.lock_now();
    assert_eq!(state.confirm.asking(), None);
    assert!(gone(&mut display, &mut state, stand.program(0)));
    // Our end of its socket went with it: nobody is left to read a yes. A program that
    // another test starts at the same moment may hold a copy of that end between its fork
    // and its exec, so the write is tried for a while before it must fail.
    assert!(nobody_reads_the_answer(&stand));
    state.confirm_answered_in(&home.folders(), number);
    assert!(!recorder_started(&home));
}

#[test]
fn a_question_that_nobody_answers_in_time_is_no_and_its_program_is_told_to_go() {
    let (mut state, mut display, home, mut stand) = ready();
    stand.connected = true;
    stand.asks(&mut state, &home, &SCREEN);
    let number = state.confirm.asking().unwrap();
    // The time of a question that is over is not the time of this one.
    state.confirm_timed_out(number.wrapping_sub(1));
    state.confirm_timed_out(number.wrapping_add(1));
    assert_eq!(state.confirm.asking(), Some(number));
    assert!(!gone(&mut display, &mut state, stand.program(0)));
    state.confirm_timed_out(number);
    assert_eq!(state.confirm.asking(), None);
    assert!(gone(&mut display, &mut state, stand.program(0)));
    assert!(!recorder_started(&home));
    assert_eq!(LONGEST, Duration::from_secs(30));
}

#[test]
fn what_is_left_of_a_question_that_is_over_does_not_answer_the_next_one() {
    let (mut state, _display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &SCREEN);
    let first = state.confirm.asking().unwrap();
    stand.says(&mut state, &home, b"n");
    stand.asks(&mut state, &home, &SCREEN);
    stand.writes(1, b"y").unwrap();
    state.confirm_answered_in(&home.folders(), first);
    assert_eq!(state.confirm.asking(), Some(first.wrapping_add(1)));
    assert!(!recorder_started(&home));
}

#[test]
fn a_box_that_says_no_leaves_by_itself_and_one_that_says_nothing_clear_is_told_to_go() {
    let (mut state, mut display, home, mut stand) = ready();
    stand.connected = true;
    stand.asks(&mut state, &home, &SCREEN);
    stand.says(&mut state, &home, b"n");
    assert!(!gone(&mut display, &mut state, stand.program(0)));
    stand.asks(&mut state, &home, &SCREEN);
    stand.says(&mut state, &home, b"yy");
    assert!(gone(&mut display, &mut state, stand.program(1)));
}

#[test]
fn a_recording_that_a_key_started_meanwhile_is_not_stopped_and_is_the_only_one() {
    let (mut state, display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &SCREEN);
    a_recorder_is_there(&mut state, &display);
    capture::clear_stop(&home.folders()).unwrap();
    stand.says(&mut state, &home, b"y");
    // The request of the screen is what the key of the screen does, and the key would stop it.
    assert!(!capture::stop_asked(&home.folders()));
    assert_eq!(state.confirm.asking(), None);
}

#[test]
fn a_window_that_was_closed_meanwhile_is_not_recorded() {
    let (mut state, _display, home, mut stand) = ready();
    let handle = state
        .toplevels
        .open(WindowId(5), "title".into(), "app".into());
    let request = Request::Window {
        sound: false,
        id: Some(handle.identifier()),
    };
    stand.asks(&mut state, &home, &request);
    assert_eq!(stand.words, ["record-window"]);
    state.forget_window(WindowId(5));
    stand.says(&mut state, &home, b"y");
    assert!(!recorder_started(&home));
}

#[test]
fn a_window_that_is_still_there_is_recorded_after_the_yes() {
    let (mut state, _display, home, mut stand) = ready();
    let handle = state
        .toplevels
        .open(WindowId(5), "title".into(), "app".into());
    let request = Request::Window {
        sound: false,
        id: Some(handle.identifier()),
    };
    stand.asks(&mut state, &home, &request);
    stand.says(&mut state, &home, b"y");
    assert!(recorder_started(&home));
}

#[test]
fn the_window_in_focus_is_asked_about_only_if_there_is_one_and_recorded_after_the_yes() {
    let (mut state, _display, home, mut stand) = ready();
    let focused = Request::Window {
        sound: false,
        id: None,
    };
    stand.asks(&mut state, &home, &focused);
    assert!(stand.words.is_empty(), "there is no window to ask about");
    state.desktop.open(WindowId(1)).unwrap();
    state.toplevels.open(WindowId(1), "t".into(), "a".into());
    stand.asks(&mut state, &home, &focused);
    assert_eq!(stand.words, ["record-window"]);
    stand.says(&mut state, &home, b"y");
    assert!(recorder_started(&home));
}

#[test]
fn a_request_that_was_confirmed_is_not_done_behind_the_lock() {
    let (mut state, _display, home, _stand) = ready();
    state.lock_now();
    state.begin_recording_in(&home.folders(), Request::Area { sound: false });
    assert_eq!(state.shot, None);
    state.begin_recording_in(&home.folders(), SCREEN);
    assert!(!recorder_started(&home));
}

#[test]
fn to_stop_and_to_pause_are_not_requests_to_begin() {
    let (mut state, _display, home, _stand) = ready();
    for request in [Request::Stop, Request::Pause] {
        assert_eq!(word_of(&request), None);
        state.begin_recording_in(&home.folders(), request);
    }
    assert!(!recorder_started(&home));
    assert!(!capture::paused(&home.folders()));
}

#[test]
fn the_keys_record_at_once_with_no_question() {
    let (mut state, _display, home, _stand) = ready();
    state.toggle_recording_in(&home.folders(), false);
    assert!(recorder_started(&home));
    assert_eq!(state.confirm.asking(), None);

    // A second press of any key of recording stops the one going on, so the key of the
    // area is tried on a session with no recording.
    let (mut state, _display, home, _stand) = ready();
    state.record_area_in(&home.folders(), false);
    assert_eq!(state.shot, Some(crate::shot::Shot::PickArea));
    assert_eq!(state.confirm.asking(), None);
}

#[test]
fn the_key_of_the_area_stops_a_recording_that_is_going_on() {
    let (mut state, _display, home, _stand) = ready();
    state.toggle_recording_in(&home.folders(), false);
    state.record_area_in(&home.folders(), false);
    assert!(capture::stop_asked(&home.folders()));
    assert_eq!(state.shot, None);
}

#[test]
fn the_word_of_a_request_is_its_kind_and_never_the_name_in_it() {
    let named = |text: &str| Some(text.to_owned());
    let screen = Request::Screen {
        sound: true,
        output: named("DP-9"),
    };
    let window = Request::Window {
        sound: false,
        id: named("w1"),
    };
    assert_eq!(word_of(&screen), Some("record-screen"));
    assert_eq!(word_of(&SCREEN), Some("record-screen"));
    assert_eq!(word_of(&window), Some("record-window"));
    assert_eq!(word_of(&Request::Area { sound: true }), Some("record-area"));
}

#[test]
fn the_program_that_asks_is_sysdeck_confirm_unless_another_is_named() {
    assert_eq!(program_named(None), OsString::from("sysdeck-confirm"));
    assert_eq!(
        program_named(Some(OsString::new())),
        OsString::from("sysdeck-confirm")
    );
    assert_eq!(
        program_named(Some(OsString::from("/opt/confirm"))),
        OsString::from("/opt/confirm")
    );
    assert_eq!(NAMED, "SYSDECK_WM_CONFIRM");
}

#[test]
fn the_answer_is_one_byte_and_reading_it_never_waits() {
    let said = |bytes: &[u8]| {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(bytes).unwrap();
        answer_of(&ours)
    };
    assert_eq!(said(b"y"), Some(true));
    assert_eq!(said(b"n"), Some(false));
    for other in [&b"yy"[..], b"nn", b"yn", b"ny", b"Y", b"N", b"\n", b"y\n"] {
        assert_eq!(said(other), None, "{other:?}");
    }
    // Nothing written yet: it does not wait for it.
    let (ours, theirs) = UnixStream::pair().unwrap();
    assert_eq!(answer_of(&ours), None);
    drop(theirs);
    assert_eq!(answer_of(&ours), None);
}
