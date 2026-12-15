//! Recording asked for by the bar, from what the user chose in its menu. The bar writes a few
//! words in a file of the folder of the session (`sysdeck_monitors::record`), and this does
//! what the key of that would do. Only the closed list of words is read, never the lock is
//! passed, a request to begin while one recording is going on is not another recording, and a
//! screen or a window that a request names is only recorded if it is there: the name is the
//! bar's, and what it names is the compositor's to check.

use std::ffi::OsString;

use sysdeck_monitors::Folders;
use sysdeck_monitors::record::{self, Request};

use super::{recorder_settings, running};
use crate::state::State;

impl State {
    /// Reads the request again, after one of the folders changed.
    pub fn follow_record_request(&mut self) {
        if let Some(folders) = Folders::of_user(&self.socket) {
            self.follow_record_request_in(&folders);
        }
    }

    fn follow_record_request_in(&mut self, folders: &Folders) {
        let asked = record::asked(folders);
        // Taken, so that it is not done twice, whatever comes of it: also what is not a request,
        // which would otherwise stay in the folder until the next one.
        let _ = record::clear_request(folders);
        let Some(request) = asked else {
            return;
        };
        if self.lock.is_locked() {
            return eprintln!("sysdeck-wm: a recording is not started behind the lock");
        }
        let going = self.recording.as_ref().is_some_and(running);
        match request {
            Request::Stop => {
                self.stop_recording(folders);
            }
            Request::Pause => self.pause_recording_in(folders),
            // Unlike the keys, which stop it: the menu offers to stop in its own words.
            Request::Screen { .. } | Request::Area { .. } | Request::Window { .. } if going => {}
            Request::Screen {
                sound,
                output: None,
            } => self.toggle_recording_in(folders, sound),
            Request::Screen {
                sound,
                output: Some(name),
            } => self.record_screen_named(folders, sound, &name),
            Request::Area { sound } => self.record_area_in(folders, sound),
            Request::Window { sound, id: None } => self.record_window_in(folders, sound),
            Request::Window {
                sound,
                id: Some(id),
            } => self.record_window_named(folders, sound, &id),
        }
    }

    /// The screen with this name, if it is there.
    fn record_screen_named(&mut self, folders: &Folders, sound: bool, name: &str) {
        if !self.space.outputs().any(|output| output.name() == name) {
            return eprintln!("sysdeck-wm: there is no screen to record by that name");
        }
        let mut arguments = recorder_settings(sound);
        arguments.push(OsString::from("--output"));
        arguments.push(OsString::from(name));
        self.start_recorder(folders, arguments);
    }

    /// The window with this identifier, if it is there.
    fn record_window_named(&mut self, folders: &Folders, sound: bool, id: &str) {
        if !self.toplevels.has_identifier(id) {
            return eprintln!("sysdeck-wm: there is no window to record by that name");
        }
        let mut arguments = recorder_settings(sound);
        arguments.push(OsString::from("--window"));
        arguments.push(OsString::from(id));
        self.start_recorder(folders, arguments);
    }
}

#[cfg(test)]
mod tests;
