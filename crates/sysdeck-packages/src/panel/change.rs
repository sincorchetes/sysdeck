//! A change, from the key that asks for it to how it ended: simulated, asked for a yes, made and
//! told while it is made.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_packagekit::{Change, Error, Finished, Package, Plan};
use sysdeck_packagekit_view::{Activity, Asked, why_not};

use super::{PackagesPanel, Stage};
use crate::{job::Request, words};

impl PackagesPanel {
    pub(super) fn start(&mut self, change: Change) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
        } else if self.send(Request::Plan(change.clone())) {
            self.stage = Stage::Planning(change);
        }
    }

    pub(super) fn take_plan(&mut self, change: &Change, result: Result<Vec<Package>, Error>) {
        if !matches!(&self.stage, Stage::Planning(asked) if asked == change) {
            return;
        }
        match result {
            Ok(packages) => {
                self.stage = Stage::Confirming(change.clone(), Plan::of(&packages));
            }
            Err(error) => {
                self.stage = Stage::Idle;
                self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
            }
        }
    }

    /// A key while the question waits for a yes. Anything but a yes is a no.
    pub(super) fn answer(&mut self, code: KeyCode) {
        let Stage::Confirming(change, _) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            return;
        };
        let title = words::doing(&change);
        let done = words::done(&change);
        if matches!(code, KeyCode::Char('y' | 'Y')) && self.send(Request::Apply(change)) {
            self.stage = Stage::Working;
            self.activity = Some(Activity::new(title));
            self.done_text = done;
        }
    }

    /// A key while what is being done, or what was done, is shown.
    pub(super) fn type_in_activity(&mut self, code: KeyCode) {
        let Some(activity) = &mut self.activity else {
            return;
        };
        match activity.handle_key(code) {
            Asked::Cancel => {
                self.send(Request::Cancel);
            }
            Asked::Close => self.activity = None,
            Asked::Nothing => {}
        }
    }

    pub(super) fn take_done(&mut self, result: &Result<Finished, Error>) {
        self.stage = Stage::Idle;
        let (text, good) = match why_not(result) {
            Some(text) => (text, false),
            None => (self.done_text.clone(), true),
        };
        if let Some(activity) = &mut self.activity {
            activity.finish(text.clone(), good);
        }
        self.notice = Some((text, good));
        if good {
            // What was installed is not what it was: the list is read again.
            self.open = None;
            self.show(self.query.clone());
        }
    }
}
