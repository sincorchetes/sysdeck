//! Recording the screen with keys of its own: `Ctrl+Print` for the screen, `Ctrl+Alt+Print` for
//! a part of it that the user drags over, and with `Shift` the sound too. The compositor starts
//! `sysdeck-record` with a connection that may see the screen, and the same key asks it to stop.
//! The program and what it saves are in `docs/design/screencast.md`.

use std::env;
use std::ffi::OsString;

use smithay::reexports::wayland_server::Client;
use sysdeck_monitors::{Folders, capture};

use crate::client::ClientState;
use crate::shot::Shot;
use crate::state::State;

const PROGRAM: &str = "sysdeck-record";

/// Whether the program of a connection is still there.
fn running(client: &Client) -> bool {
    client
        .get_data::<ClientState>()
        .is_some_and(|state| !state.is_gone())
}

impl State {
    /// The key of recording: stops the recording that is going on, or starts one of the
    /// screen with the keyboard.
    pub fn toggle_recording(&mut self, sound: bool) {
        if self.stop_recording() {
            return;
        }
        let arguments = self.recorder_arguments(sound);
        self.start_recorder(arguments);
    }

    /// The key of recording a part: stops the recording that is going on, or lets the user
    /// drag over the screen. What is chosen comes back in a file (`follow_pick`).
    pub fn record_area(&mut self, sound: bool) {
        if self.stop_recording() {
            return;
        }
        self.pending_area = Some(self.recorder_arguments(sound));
        // Taken by the screen, which composes the picture to drag over.
        self.shot = Some(Shot::PickArea);
        self.needs_redraw = true;
    }

    /// The user chose a part: the recording of it starts. A part that nobody waits for is
    /// forgotten.
    pub fn follow_pick(&mut self) {
        let Some(folders) = Folders::of_user(&self.socket) else {
            return;
        };
        let Some([x, y, width, height]) = capture::picked(&folders) else {
            return;
        };
        let _ = capture::clear_pick(&folders);
        let Some(mut arguments) = self.pending_area.take() else {
            return;
        };
        arguments.push(OsString::from("--area"));
        arguments.extend([x, y, width, height].map(|number| OsString::from(number.to_string())));
        self.start_recorder(arguments);
    }

    /// Asks the recording that is going on to stop. Whether there was one.
    fn stop_recording(&mut self) -> bool {
        if !self.recording.as_ref().is_some_and(running) {
            return false;
        }
        match Folders::of_user(&self.socket) {
            Some(folders) => {
                if let Err(error) = capture::ask_stop(&folders) {
                    eprintln!("sysdeck-wm: could not ask the recording to stop: {error}");
                }
            }
            None => eprintln!("sysdeck-wm: no folder to say that recording stops in"),
        }
        true
    }

    fn start_recorder(&mut self, arguments: Vec<OsString>) {
        if let Some(folders) = Folders::of_user(&self.socket) {
            // One left by a recording that ended badly is not for this one.
            let _ = capture::clear_stop(&folders);
        }
        let program = env::var_os("SYSDECK_WM_RECORD").unwrap_or_else(|| OsString::from(PROGRAM));
        match self.start_session_program(&program, &arguments, ClientState::recorder()) {
            Ok(client) => self.recording = Some(client),
            Err(error) => eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            ),
        }
    }

    /// What the recorder is told: the sound if wanted, and the screen with the keyboard.
    fn recorder_arguments(&self, sound: bool) -> Vec<OsString> {
        let mut arguments = Vec::new();
        if sound {
            arguments.push(OsString::from("--sound"));
        }
        if let Some(output) = self.current_output() {
            arguments.push(OsString::from("--output"));
            arguments.push(OsString::from(output.name()));
        }
        arguments
    }
}
