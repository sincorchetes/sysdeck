#![allow(clippy::unwrap_used)]

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use sysdeck_compositor::output::{Mode, Output, PhysicalProperties, Subpixel};
use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;

use super::*;
use crate::app::App;
use crate::sync::ExplicitSync;
use sysdeck_wm_tree::WindowId;

/// The compositor, with the display it listens on kept alive.
pub(crate) fn compositor() -> (State, Display<State>) {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    let state = State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
        events.handle(),
    )
    .unwrap();
    (state, display)
}

/// Folders of a test of its own, taken away at the end.
pub(crate) struct Home(PathBuf);

impl Home {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(
            std::env::temp_dir().join(format!("sysdeck-record-wm-{}-{number}", std::process::id())),
        )
    }

    pub(crate) fn folders(&self) -> Folders {
        Folders {
            config: self.0.join("config"),
            session: self.0.join("session"),
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A recorder that is there: a connection of the role of one, that has not gone.
pub(super) fn a_recorder_is_there(state: &mut State, display: &Display<State>) {
    let (ours, _theirs) = UnixStream::pair().unwrap();
    let client = display
        .handle()
        .insert_client(ours, Arc::new(ClientState::recorder()))
        .unwrap();
    state.recording = Some(client);
}

pub(super) fn a_screen_is_there(state: &mut State, name: &str) {
    let output = Output::new(
        name.to_owned(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: String::new(),
            model: String::new(),
            serial_number: String::new(),
        },
    );
    let mode = Mode {
        size: (800, 600).into(),
        refresh: 60_000,
    };
    output.change_current_state(Some(mode), None, None, Some((0, 0).into()));
    assert!(state.add_screen(&output));
}

fn words(arguments: &[OsString]) -> Vec<String> {
    arguments
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_recorder_is_told_the_sound_and_the_screen_with_the_keyboard() {
    let (mut state, _display) = compositor();
    // No screen yet, and no sound.
    assert!(state.recorder_arguments(false).is_empty());
    assert_eq!(
        words(&state.recorder_arguments(true)),
        ["--sound", "desktop"]
    );
    a_screen_is_there(&mut state, "DP-9");
    assert_eq!(
        words(&state.recorder_arguments(false)),
        ["--output", "DP-9"]
    );
    assert_eq!(
        words(&state.recorder_arguments(true)),
        ["--sound", "desktop", "--output", "DP-9"]
    );
}

#[test]
fn the_key_of_a_part_waits_for_the_user_to_drag_and_the_screen_is_composed() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    a_screen_is_there(&mut state, "DP-9");
    state.needs_redraw = false;
    state.record_area_in(&home.folders(), true);
    assert_eq!(state.shot, Some(Shot::PickArea));
    assert!(state.needs_redraw);
    assert_eq!(
        words(&state.pending_area.clone().unwrap()),
        ["--sound", "desktop", "--output", "DP-9"]
    );
    // Nothing was started yet: that is for when the part is chosen.
    assert!(state.recording.is_none());
}

#[test]
fn the_same_key_stops_the_recording_that_is_going_on_and_starts_nothing() {
    let (mut state, display) = compositor();
    let home = Home::new();
    a_recorder_is_there(&mut state, &display);
    state.toggle_recording_in(&home.folders(), false);
    assert!(capture::stop_asked(&home.folders()));
    state.pending_area = None;
    state.record_area_in(&home.folders(), false);
    // The key of a part stops it as well, and does not ask to drag again.
    assert_eq!(state.shot, None);
    assert!(state.pending_area.is_none());
}

#[test]
fn a_key_with_no_recording_going_on_asks_for_no_stop() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    // One left by a recording that ended badly is forgotten, not obeyed.
    capture::ask_stop(&home.folders()).unwrap();
    state.toggle_recording_in(&home.folders(), false);
    assert!(!capture::stop_asked(&home.folders()));
}

#[test]
fn a_part_that_was_chosen_starts_the_recording_and_is_forgotten() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    capture::pick(&home.folders(), [10, 20, 300, 200]).unwrap();
    capture::ask_stop(&home.folders()).unwrap();
    state.pending_area = Some(vec![OsString::from("--sound")]);
    state.follow_pick_in(&home.folders());
    // It is taken, so that it is not used twice, and so is what waited for it.
    assert_eq!(capture::picked(&home.folders()), None);
    assert!(state.pending_area.is_none());
    // The recorder is started clean: a request to stop of the one before is not for it.
    assert!(!capture::stop_asked(&home.folders()));
}

#[test]
fn a_part_that_nobody_waits_for_is_forgotten_and_starts_nothing() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    capture::pick(&home.folders(), [1, 2, 3, 4]).unwrap();
    capture::ask_stop(&home.folders()).unwrap();
    state.follow_pick_in(&home.folders());
    assert_eq!(capture::picked(&home.folders()), None);
    assert!(state.recording.is_none());
    // Nothing was started, so nothing was cleaned either.
    assert!(capture::stop_asked(&home.folders()));
}

#[test]
fn what_waits_for_a_part_waits_until_one_is_chosen() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    state.pending_area = Some(vec![OsString::from("--sound")]);
    state.follow_pick_in(&home.folders());
    assert!(state.pending_area.is_some());
}

#[test]
fn only_a_recorder_that_has_not_gone_is_running() {
    let (mut state, display) = compositor();
    let home = Home::new();
    assert!(!state.stop_recording(&home.folders()));
    a_recorder_is_there(&mut state, &display);
    assert!(state.recording.as_ref().is_some_and(running));
    assert!(state.stop_recording(&home.folders()));
}

#[test]
fn the_key_with_shift_records_what_is_played_unless_the_user_chose_another() {
    assert_eq!(sound_mode(None), "desktop");
    assert_eq!(sound_mode(Some(OsStr::new("desktop"))), "desktop");
    assert_eq!(sound_mode(Some(OsStr::new("mic"))), "mic");
    assert_eq!(sound_mode(Some(OsStr::new("both"))), "both");
    // Anything else is not one of the three, and nothing of it reaches the recorder.
    for other in ["", "loud", "MIC", "mic both", "--output"] {
        assert_eq!(sound_mode(Some(OsStr::new(other))), "desktop", "{other}");
    }
}

#[test]
fn the_key_of_a_window_stops_the_recording_that_is_going_on_and_records_no_other() {
    let (mut state, display) = compositor();
    let home = Home::new();
    a_recorder_is_there(&mut state, &display);
    state.record_window_in(&home.folders(), false);
    assert!(capture::stop_asked(&home.folders()));
}

#[test]
fn the_key_of_a_window_with_no_window_in_focus_starts_nothing() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    capture::ask_stop(&home.folders()).unwrap();
    state.record_window_in(&home.folders(), false);
    assert!(state.recording.is_none());
    // Nothing was started, so nothing was cleaned either.
    assert!(capture::stop_asked(&home.folders()));
}

#[test]
fn the_window_that_has_the_focus_is_recorded_by_the_identifier_it_is_listed_with() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    assert_eq!(state.focused_identifier(), None);
    state.desktop.open(WindowId(1)).unwrap();
    // It has the focus, but is not in the list: there is nothing to say of it.
    assert_eq!(state.focused_identifier(), None);
    let handle = state.toplevels.open(WindowId(1), "t".into(), "a".into());
    assert_eq!(state.focused_identifier(), Some(handle.identifier()));
    // The recorder is started clean, with the sound and the window.
    capture::ask_stop(&home.folders()).unwrap();
    state.record_window_in(&home.folders(), true);
    assert!(!capture::stop_asked(&home.folders()));
}

#[test]
fn the_sound_is_told_to_the_recorder_only_when_it_is_wanted() {
    assert!(sound_arguments(false).is_empty());
    assert_eq!(words(&sound_arguments(true)), ["--sound", "desktop"]);
}

#[test]
fn the_quality_is_told_to_the_recorder_only_if_it_is_one_of_the_three() {
    assert!(quality_arguments(None).is_empty());
    for word in ["low", "medium", "high"] {
        assert_eq!(
            words(&quality_arguments(Some(OsStr::new(word)))),
            ["--quality", word]
        );
    }
    for other in ["", "ultra", "High", "low --folder /"] {
        assert!(
            quality_arguments(Some(OsStr::new(other))).is_empty(),
            "{other}"
        );
    }
}

#[test]
fn the_folder_is_told_to_the_recorder_only_if_it_is_a_complete_path() {
    assert!(folder_arguments(None).is_empty());
    assert_eq!(
        words(&folder_arguments(Some(OsStr::new("/home/alice/Clips")))),
        ["--folder", "/home/alice/Clips"]
    );
    for other in ["", "Clips", "~/Videos", "../x"] {
        assert!(
            folder_arguments(Some(OsStr::new(other))).is_empty(),
            "{other}"
        );
    }
}

#[test]
fn the_key_of_pausing_pauses_and_goes_on_only_while_a_recording_is_going_on() {
    let (mut state, display) = compositor();
    let home = Home::new();
    state.pause_recording_in(&home.folders());
    assert!(!capture::paused(&home.folders()));
    a_recorder_is_there(&mut state, &display);
    state.pause_recording_in(&home.folders());
    assert!(capture::paused(&home.folders()));
    state.pause_recording_in(&home.folders());
    assert!(!capture::paused(&home.folders()));
}

#[test]
fn a_new_recording_does_not_start_paused_and_pausing_is_not_stopping() {
    let (mut state, display) = compositor();
    let home = Home::new();
    capture::toggle_pause(&home.folders()).unwrap();
    state.start_recorder(&home.folders(), Vec::new());
    assert!(!capture::paused(&home.folders()));
    a_recorder_is_there(&mut state, &display);
    state.pause_recording_in(&home.folders());
    assert!(!capture::stop_asked(&home.folders()));
}
