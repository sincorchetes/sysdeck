//! Recording the screen with keys of its own: `Ctrl+Print` for the screen, `Ctrl+Super+Print` (`Ctrl+Alt+Print` nested) for
//! a part of it that the user drags over, and with `Shift` the sound too. The compositor starts
//! `sysdeck-record` with a connection that may see the screen, and the same key asks it to stop.
//! The program and what it saves are in `docs/design/screencast.md`.

use std::env;
use std::ffi::{OsStr, OsString};

use sysdeck_compositor::reexports::wayland_server::Client;
use sysdeck_monitors::{Folders, capture};

use crate::client::ClientState;
use crate::shot::Shot;
use crate::state::State;

const PROGRAM: &str = "sysdeck-record";

/// What of the sound the key with `Shift` records: `mic`, `desktop` or `both`.
const SOUND: &str = "SYSDECK_WM_RECORD_SOUND";

/// What the user chose with `SYSDECK_WM_RECORD_SOUND`, if it is one of the three: what the
/// machine plays, which is what is wanted most, if it is not said or is something else.
fn sound_mode(wanted: Option<&OsStr>) -> &'static str {
    match wanted.and_then(OsStr::to_str) {
        Some("mic") => "mic",
        Some("both") => "both",
        _ => "desktop",
    }
}

/// What the recorder is told of the sound, if it is wanted.
fn sound_arguments(sound: bool) -> Vec<OsString> {
    if !sound {
        return Vec::new();
    }
    let wanted = env::var_os(SOUND);
    vec![
        OsString::from("--sound"),
        OsString::from(sound_mode(wanted.as_deref())),
    ]
}

/// How much of each picture the video keeps: `low`, `medium` or `high`.
const QUALITY: &str = "SYSDECK_WM_RECORD_QUALITY";

/// Where the videos are saved, a complete path, instead of `~/Videos`.
const FOLDER: &str = "SYSDECK_WM_RECORD_FOLDER";

/// What the recorder is told of the quality, if the user chose one of the three.
fn quality_arguments(wanted: Option<&OsStr>) -> Vec<OsString> {
    match wanted.and_then(OsStr::to_str) {
        Some(word @ ("low" | "medium" | "high")) => {
            vec![OsString::from("--quality"), OsString::from(word)]
        }
        _ => Vec::new(),
    }
}

/// What the recorder is told of the folder, if the user chose a complete path. The recorder
/// looks at it again: this only keeps what is plainly not one from being passed on.
fn folder_arguments(wanted: Option<&OsStr>) -> Vec<OsString> {
    match wanted {
        Some(path) if std::path::Path::new(path).is_absolute() => {
            vec![OsString::from("--folder"), path.to_owned()]
        }
        _ => Vec::new(),
    }
}

/// All the user chose for a recording, besides what to record: the sound, the quality and the
/// folder.
fn recorder_settings(sound: bool) -> Vec<OsString> {
    let mut arguments = sound_arguments(sound);
    arguments.extend(quality_arguments(env::var_os(QUALITY).as_deref()));
    arguments.extend(folder_arguments(env::var_os(FOLDER).as_deref()));
    arguments
}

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
        match Folders::of_user(&self.socket) {
            Some(folders) => self.toggle_recording_in(&folders, sound),
            None => eprintln!("sysdeck-wm: no folder to say that recording stops in"),
        }
    }

    /// The key of recording a part: stops the recording that is going on, or lets the user
    /// drag over the screen. What is chosen comes back in a file (`follow_pick`).
    pub fn record_area(&mut self, sound: bool) {
        match Folders::of_user(&self.socket) {
            Some(folders) => self.record_area_in(&folders, sound),
            None => eprintln!("sysdeck-wm: no folder to say that recording stops in"),
        }
    }

    /// The key of recording a window: stops the recording that is going on, or records the
    /// window that has the focus.
    pub fn record_window(&mut self, sound: bool) {
        match Folders::of_user(&self.socket) {
            Some(folders) => self.record_window_in(&folders, sound),
            None => eprintln!("sysdeck-wm: no folder to say that recording stops in"),
        }
    }

    /// The key of pausing: pauses the recording that is going on, or goes on with it. With no
    /// recording it does nothing.
    pub fn pause_recording(&mut self) {
        match Folders::of_user(&self.socket) {
            Some(folders) => self.pause_recording_in(&folders),
            None => eprintln!("sysdeck-wm: no folder to say that recording pauses in"),
        }
    }

    fn pause_recording_in(&mut self, folders: &Folders) {
        if !self.recording.as_ref().is_some_and(running) {
            return;
        }
        match capture::toggle_pause(folders) {
            Ok(true) => eprintln!("sysdeck-wm: the recording was paused"),
            Ok(false) => eprintln!("sysdeck-wm: the recording goes on"),
            Err(error) => eprintln!("sysdeck-wm: could not pause the recording: {error}"),
        }
    }

    /// The user chose a part: the recording of it starts. A part that nobody waits for is
    /// forgotten.
    pub fn follow_pick(&mut self) {
        if let Some(folders) = Folders::of_user(&self.socket) {
            self.follow_pick_in(&folders);
        }
    }

    fn toggle_recording_in(&mut self, folders: &Folders, sound: bool) {
        if self.stop_recording(folders) {
            return;
        }
        let arguments = self.recorder_arguments(sound);
        self.start_recorder(folders, arguments);
    }

    fn record_window_in(&mut self, folders: &Folders, sound: bool) {
        if self.stop_recording(folders) {
            return;
        }
        let Some(identifier) = self.focused_identifier() else {
            return eprintln!("sysdeck-wm: there is no window to record");
        };
        let mut arguments = recorder_settings(sound);
        arguments.push(OsString::from("--window"));
        arguments.push(OsString::from(identifier));
        self.start_recorder(folders, arguments);
    }

    /// The identifier that the list of windows gives the one that has the focus.
    fn focused_identifier(&self) -> Option<String> {
        let window = self.desktop.focused()?;
        Some(self.toplevels.handle_of(window)?.identifier())
    }

    fn record_area_in(&mut self, folders: &Folders, sound: bool) {
        if self.stop_recording(folders) {
            return;
        }
        self.pending_area = Some(self.recorder_arguments(sound));
        // Taken by the screen, which composes the picture to drag over.
        self.shot = Some(Shot::PickArea);
        self.needs_redraw = true;
    }

    fn follow_pick_in(&mut self, folders: &Folders) {
        let Some([x, y, width, height]) = capture::picked(folders) else {
            return;
        };
        let _ = capture::clear_pick(folders);
        let Some(mut arguments) = self.pending_area.take() else {
            return;
        };
        arguments.push(OsString::from("--area"));
        arguments.extend([x, y, width, height].map(|number| OsString::from(number.to_string())));
        self.start_recorder(folders, arguments);
    }

    /// Asks the recording that is going on to stop. Whether there was one.
    fn stop_recording(&mut self, folders: &Folders) -> bool {
        if !self.recording.as_ref().is_some_and(running) {
            return false;
        }
        match capture::ask_stop(folders) {
            Ok(()) => eprintln!("sysdeck-wm: the recording was asked to stop"),
            Err(error) => eprintln!("sysdeck-wm: could not ask the recording to stop: {error}"),
        }
        true
    }

    fn start_recorder(&mut self, folders: &Folders, arguments: Vec<OsString>) {
        // One left by a recording that ended badly is not for this one.
        let _ = capture::clear_stop(folders);
        let _ = capture::clear_pause(folders);
        let _ = sysdeck_monitors::record::set_active(folders, None);
        let program = env::var_os("SYSDECK_WM_RECORD").unwrap_or_else(|| OsString::from(PROGRAM));
        match self.start_with_pixels(&program, &arguments, ClientState::recorder()) {
            Ok(client) => self.recording = Some(client),
            Err(error) => eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            ),
        }
    }

    /// What the recorder is told: the sound if wanted, and the screen with the keyboard.
    fn recorder_arguments(&self, sound: bool) -> Vec<OsString> {
        let mut arguments = recorder_settings(sound);
        if let Some(output) = self.current_output() {
            arguments.push(OsString::from("--output"));
            arguments.push(OsString::from(output.name()));
        }
        arguments
    }
}

mod confirm;
mod request;

pub use confirm::Confirm;

#[cfg(test)]
pub(crate) mod tests;
