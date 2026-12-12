//! Recording the screen with a key of its own: `Ctrl+Print`, and with `Shift` the sound too.
//! The compositor starts `sysdeck-record` with a connection that may see the screen, and the
//! same key asks it to stop. The program and what it saves are in `docs/design/screencast.md`.

use std::env;
use std::ffi::OsString;

use smithay::reexports::wayland_server::Client;
use sysdeck_monitors::{Folders, capture};

use crate::client::ClientState;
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
        let Some(folders) = Folders::of_user(&self.socket) else {
            return eprintln!("sysdeck-wm: no folder to say that recording stops in");
        };
        if self.recording.as_ref().is_some_and(running) {
            if let Err(error) = capture::ask_stop(&folders) {
                eprintln!("sysdeck-wm: could not ask the recording to stop: {error}");
            }
            return;
        }
        // One left by a recording that ended badly is not for this one.
        let _ = capture::clear_stop(&folders);
        let program = env::var_os("SYSDECK_WM_RECORD").unwrap_or_else(|| OsString::from(PROGRAM));
        let arguments = self.recorder_arguments(sound);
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
