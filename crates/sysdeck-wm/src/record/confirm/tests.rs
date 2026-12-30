#![allow(clippy::unwrap_used)]

use std::io::Write;
use std::sync::Arc;

use sysdeck_compositor::reexports::wayland_server::Display;
use sysdeck_monitors::capture;
use sysdeck_monitors::record;

use super::*;
use crate::record::tests::{Home, a_screen_is_there, compositor};
use crate::shot::Shot;

/// In the place of `sysdeck-confirm`: the words it was started with, and its end of the socket
/// of each question.
#[derive(Default)]
pub(crate) struct Stand {
    pub words: Vec<&'static str>,
    pub ends: Vec<UnixStream>,
    /// The program cannot be started.
    pub missing: bool,
    /// Each box has a connection, as the real one has: they are kept here.
    pub connected: bool,
    pub programs: Vec<Client>,
    connections: Vec<UnixStream>,
}

impl Stand {
    /// Leaves `request` in the folder and has the compositor read it.
    /// The tests ask again at once; the while of quiet after a no has a test of its own.
    pub fn asks(&mut self, state: &mut State, home: &Home, request: &Request) {
        state.confirm.quiet.end();
        record::ask(&home.folders(), request).unwrap();
        self.follow(state, home);
    }

    pub fn follow(&mut self, state: &mut State, home: &Home) {
        let folders = home.folders();
        state.follow_record_request_in(&folders, &mut |state, word| self.start(state, word));
    }

    fn start(&mut self, state: &mut State, word: &'static str) -> io::Result<Asked> {
        if self.missing {
            return Err(io::Error::other("no such program"));
        }
        let (ours, theirs) = UnixStream::pair()?;
        self.words.push(word);
        self.ends.push(theirs);
        let program = self.connected.then(|| {
            let (connection, theirs) = UnixStream::pair().unwrap();
            // Kept open, as a program that is still there keeps it.
            self.connections.push(theirs);
            let client = Arc::new(ClientState::confirm());
            state.display.insert_client(connection, client).unwrap()
        });
        self.programs.extend(program.clone());
        Ok(Asked {
            answer: ours,
            program,
        })
    }

    /// The box writes `bytes`, and the compositor finds its socket readable.
    pub fn says(&mut self, state: &mut State, home: &Home, bytes: &[u8]) {
        self.ends.last().unwrap().write_all(bytes).unwrap();
        self.is_read(state, home);
    }

    /// The box of question `nth`, from 0, writes `bytes`, and nobody is told.
    pub fn writes(&self, nth: usize, bytes: &[u8]) -> io::Result<()> {
        self.ends.get(nth).unwrap().write_all(bytes)
    }

    /// The connection of the box of question `nth`, from 0.
    pub fn program(&self, nth: usize) -> &Client {
        self.programs.get(nth).unwrap()
    }

    /// The box ends without a word.
    pub fn leaves(&mut self, state: &mut State, home: &Home) {
        self.ends.clear();
        self.is_read(state, home);
    }

    fn is_read(&self, state: &mut State, home: &Home) {
        let number = state.confirm.asking().unwrap();
        state.confirm_answered_in(&home.folders(), number);
    }
}

pub(crate) const SCREEN: Request = Request::Screen {
    sound: false,
    output: None,
};

/// A compositor with a screen, a folder with a request to stop left in it, which starting the
/// recorder clears, and what stands for the box.
fn ready() -> (State, Display<State>, Home, Stand) {
    let (mut state, display) = compositor();
    let home = Home::new();
    a_screen_is_there(&mut state, "DP-9");
    capture::ask_stop(&home.folders()).unwrap();
    (state, display, home, Stand::default())
}

/// Whether the recorder was started: what it is started clean of is gone.
fn recorder_started(home: &Home) -> bool {
    !capture::stop_asked(&home.folders())
}

#[test]
fn a_request_to_begin_starts_no_recorder_and_leaves_a_question_of_its_kind() {
    let (mut state, _display, home, mut stand) = ready();
    for (request, word) in [
        (SCREEN, "record-screen"),
        (Request::Area { sound: true }, "record-area"),
        (
            Request::Screen {
                sound: true,
                output: Some("DP-9".to_owned()),
            },
            "record-screen",
        ),
    ] {
        stand.asks(&mut state, &home, &request);
        assert_eq!(stand.words.last(), Some(&word));
        assert!(state.confirm.asking().is_some(), "{word}");
        assert!(!recorder_started(&home), "{word}");
        assert_eq!(state.shot, None, "{word}");
        assert!(state.pending_area.is_none(), "{word}");
        assert_eq!(record::asked(&home.folders()), None, "{word}");
        stand.says(&mut state, &home, b"n");
        assert_eq!(state.confirm.asking(), None, "{word}");
    }
    assert_eq!(stand.words.len(), 3);
}

#[test]
fn a_yes_starts_the_recording_that_was_asked_for() {
    let (mut state, _display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &SCREEN);
    stand.says(&mut state, &home, b"y");
    assert!(recorder_started(&home));
    assert_eq!(state.confirm.asking(), None);
}

#[test]
fn a_yes_to_a_part_lets_the_user_drag_like_the_key_does() {
    let (mut state, _display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &Request::Area { sound: true });
    stand.says(&mut state, &home, b"y");
    assert_eq!(state.shot, Some(Shot::PickArea));
    assert!(state.pending_area.is_some());
}

#[test]
fn a_yes_to_a_screen_by_name_records_it() {
    let (mut state, _display, home, mut stand) = ready();
    let named = Request::Screen {
        sound: false,
        output: Some("DP-9".to_owned()),
    };
    stand.asks(&mut state, &home, &named);
    stand.says(&mut state, &home, b"y");
    assert!(recorder_started(&home));
}

#[test]
fn anything_but_one_y_is_no_and_the_question_is_over() {
    for said in [
        &b"n"[..],
        b"Y",
        b"1",
        b"\0",
        b"yy",
        b"yn",
        b"ny",
        b"yes",
        b"",
    ] {
        let (mut state, _display, home, mut stand) = ready();
        stand.asks(&mut state, &home, &SCREEN);
        stand.says(&mut state, &home, said);
        assert!(!recorder_started(&home), "{said:?}");
        assert_eq!(state.confirm.asking(), None, "{said:?}");
    }
}

#[test]
fn a_box_that_ends_without_a_word_is_no() {
    let (mut state, _display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &SCREEN);
    stand.leaves(&mut state, &home);
    assert!(!recorder_started(&home));
    assert_eq!(state.confirm.asking(), None);
}

#[test]
fn a_second_request_while_one_waits_is_dropped_and_the_first_is_still_answered() {
    let (mut state, _display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &Request::Area { sound: false });
    let first = state.confirm.asking();
    stand.asks(&mut state, &home, &SCREEN);
    assert_eq!(stand.words, ["record-area"], "no second box");
    assert_eq!(state.confirm.asking(), first);
    assert_eq!(record::asked(&home.folders()), None);
    stand.says(&mut state, &home, b"y");
    // The first is what is done, not the one that was dropped.
    assert_eq!(state.shot, Some(Shot::PickArea));
    assert!(!recorder_started(&home));
}

#[test]
fn each_question_has_a_number_of_its_own() {
    let (mut state, _display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &SCREEN);
    assert_eq!(state.confirm.asking(), Some(1));
    stand.says(&mut state, &home, b"n");
    stand.asks(&mut state, &home, &SCREEN);
    assert_eq!(state.confirm.asking(), Some(2));
}

#[test]
fn if_the_box_cannot_be_started_nothing_is_recorded_and_nothing_waits() {
    let (mut state, _display, home, mut stand) = ready();
    stand.missing = true;
    stand.asks(&mut state, &home, &SCREEN);
    assert_eq!(state.confirm.asking(), None);
    assert!(!recorder_started(&home));
    assert_eq!(record::asked(&home.folders()), None);
}

#[test]
fn after_a_no_a_request_that_comes_at_once_puts_no_box_up() {
    let (mut state, _display, home, mut stand) = ready();
    stand.asks(&mut state, &home, &SCREEN);
    stand.says(&mut state, &home, b"n");
    // A second request at once, as a program that asks in a loop: the box does not come again.
    record::ask(&home.folders(), &SCREEN).unwrap();
    stand.follow(&mut state, &home);
    assert_eq!(state.confirm.asking(), None);
    assert_eq!(stand.words.len(), 1, "one box, not two");
    assert!(!recorder_started(&home));
}
