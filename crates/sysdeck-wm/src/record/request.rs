//! Recording asked for by the bar, from what the user chose in its menu. The bar writes a few
//! words in a file of the folder of the session (`sysdeck_monitors::record`), and this does
//! what the key of that would do. Only the closed list of words is read, never the lock is
//! passed, and a request to begin while one recording is going on is not another recording.

use sysdeck_monitors::Folders;
use sysdeck_monitors::record::{self, Request};

use super::running;
use crate::state::State;

impl State {
    /// Reads the request again, after one of the folders changed.
    pub fn follow_record_request(&mut self) {
        if let Some(folders) = Folders::of_user(&self.socket) {
            self.follow_record_request_in(&folders);
        }
    }

    fn follow_record_request_in(&mut self, folders: &Folders) {
        let Some(request) = record::asked(folders) else {
            return;
        };
        // Taken, so that it is not done twice, whatever comes of it.
        let _ = record::clear_request(folders);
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
            Request::Screen { sound } => self.toggle_recording_in(folders, sound),
            Request::Area { sound } => self.record_area_in(folders, sound),
            Request::Window { sound } => self.record_window_in(folders, sound),
        }
    }
}

#[cfg(test)]
mod tests;
