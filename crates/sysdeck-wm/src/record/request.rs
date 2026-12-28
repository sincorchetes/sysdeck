//! Recording asked for by the bar, from what the user chose in its menu. The bar writes a few
//! words in a file of the folder of the session (`sysdeck_monitors::record`), and this does
//! what the key of that would do. Only the closed list of words is read, never the lock is
//! passed, a request to begin while one recording is going on is not another recording, and a
//! screen or a window that a request names is only recorded if it is there: the name is the
//! bar's, and what it names is the compositor's to check.
//!
//! Any program of the user can write that file, so a request **to begin** is not done at once:
//! the user is asked on the screen (`confirm.rs`), and on yes the request is checked again, as if
//! it had just arrived, and done. To stop and to pause are done at once.

use std::ffi::OsString;

use sysdeck_monitors::Folders;
use sysdeck_monitors::record::{self, Request};

use super::confirm::Ask;
use super::{recorder_settings, running};
use crate::state::State;

impl State {
    /// Reads the request again, after one of the folders changed.
    pub fn follow_record_request(&mut self) {
        if let Some(folders) = Folders::of_user(&self.socket) {
            self.follow_record_request_in(&folders, &mut Self::start_confirm);
        }
    }

    /// `ask` puts the question of a request to begin on the screen.
    pub(super) fn follow_record_request_in(&mut self, folders: &Folders, ask: &mut Ask<'_>) {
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
        match request {
            Request::Stop => {
                self.stop_recording(folders);
            }
            Request::Pause => self.pause_recording_in(folders),
            begin => {
                if self.may_begin(&begin) {
                    self.ask_to_confirm(begin, ask);
                }
            }
        }
    }

    /// Whether a request to begin can be done now: not behind the lock, not while a recording is
    /// going on, and only if what it names is there.
    fn may_begin(&self, request: &Request) -> bool {
        if self.lock.is_locked() {
            eprintln!("sysdeck-wm: a recording is not started behind the lock");
            return false;
        }
        // Unlike the keys, which stop it: the menu offers to stop in its own words.
        if self.recording.as_ref().is_some_and(running) {
            return false;
        }
        match request {
            Request::Screen {
                output: Some(name), ..
            } => self.has_screen_named(name),
            Request::Window { id: Some(id), .. } => self.has_window_named(id),
            Request::Window { id: None, .. } => self.has_window_in_focus(),
            _ => true,
        }
    }

    /// A request to begin that the user said yes to: looked at again, since the screen may have
    /// been locked, a recording started with a key or the window closed meanwhile, and then done
    /// as the key of that does.
    pub(super) fn begin_recording_in(&mut self, folders: &Folders, request: Request) {
        if !self.may_begin(&request) {
            return;
        }
        match request {
            Request::Screen {
                sound,
                output: None,
            } => self.toggle_recording_in(folders, sound),
            Request::Screen {
                sound,
                output: Some(name),
            } => self.record_named(folders, sound, "--output", &name),
            Request::Area { sound } => self.record_area_in(folders, sound),
            Request::Window { sound, id: None } => self.record_window_in(folders, sound),
            Request::Window {
                sound,
                id: Some(id),
            } => self.record_named(folders, sound, "--window", &id),
            Request::Stop | Request::Pause => {}
        }
    }

    fn has_screen_named(&self, name: &str) -> bool {
        let there = self.space.outputs().any(|output| output.name() == name);
        if !there {
            eprintln!("sysdeck-wm: there is no screen to record by that name");
        }
        there
    }

    fn has_window_named(&self, id: &str) -> bool {
        let there = self.toplevels.has_identifier(id);
        if !there {
            eprintln!("sysdeck-wm: there is no window to record by that name");
        }
        there
    }

    fn has_window_in_focus(&self) -> bool {
        let there = self.focused_identifier().is_some();
        if !there {
            eprintln!("sysdeck-wm: there is no window to record");
        }
        there
    }

    /// The screen or the window with this name, which `may_begin` found there.
    fn record_named(&mut self, folders: &Folders, sound: bool, kind: &str, name: &str) {
        let mut arguments = recorder_settings(sound);
        arguments.push(OsString::from(kind));
        arguments.push(OsString::from(name));
        self.start_recorder(folders, arguments);
    }
}

#[cfg(test)]
mod tests;
