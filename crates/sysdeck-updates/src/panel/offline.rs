//! Updates for the next start: downloaded now, installed by the system before the rest of it is
//! up. `d` asks for it as `u` asks for an update, and `x` takes it back, each with a `y` first.
//! sysdeck never restarts the machine.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_packagekit::{Error, Offline};

use super::{Stage, UpdatesPanel};
use crate::job::Request;

impl UpdatesPanel {
    pub(super) fn ask_to_unschedule(&mut self) {
        if self.offline.scheduled {
            self.stage = Stage::AskingUnschedule;
        } else {
            self.notice = Some((t!("nothing_scheduled").into_owned(), false));
        }
    }

    pub(super) fn answer_unschedule(&mut self, code: KeyCode) {
        self.stage = Stage::Idle;
        if matches!(code, KeyCode::Char('y' | 'Y')) {
            self.send(Request::Unschedule);
        }
    }

    pub(super) fn take_offline(&mut self, result: Result<Offline, Error>) {
        match result {
            Ok(offline) => self.offline = offline,
            Err(error) => {
                self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
            }
        }
    }
}
