//! A change, from the key that asks for it to how it ended: simulated, asked for a yes, made and
//! told while it is made.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_packagekit::{Error, Exit, Finished, Package, Plan};
use sysdeck_packagekit_view::{Activity, Asked, why_not};

use super::{PackagesPanel, Stage, State};
use crate::{act::Act, job::Request};

impl PackagesPanel {
    pub(super) fn start(&mut self, act: Act) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
        } else if !act.simulated() {
            self.stage = Stage::Confirming(act, None);
        } else if self.send(Request::Plan(act.clone())) {
            self.stage = Stage::Planning(act);
        }
    }

    /// Has the package manager read its repositories again, and then the list. Nothing is
    /// asked first: it changes no package. A declarative system only reads the list.
    pub(super) fn refresh(&mut self) {
        // With pacman, lists read without updating would leave the next install partial.
        if self.state != State::Ready || self.declarative() || self.whole() {
            self.send(Request::Daemon);
            self.show(self.query.clone());
        } else {
            self.make(Act::Refresh);
        }
    }

    pub(super) fn make(&mut self, act: Act) {
        if self.send(Request::Apply(act.clone())) {
            self.stage = Stage::Working;
            self.activity = Some(Activity::new(act.doing()));
            self.made = Some(act);
        }
    }

    pub(super) fn take_plan(&mut self, act: &Act, result: Result<Vec<Package>, Error>) {
        if !matches!(&self.stage, Stage::Planning(asked) if asked == act) {
            return;
        }
        match result {
            Ok(packages) if self.leave_to_the_user(act, &packages) => {}
            Ok(packages) => {
                self.stage = Stage::Confirming(act.clone(), Some(Plan::of(&packages)));
            }
            Err(error) => {
                self.stage = Stage::Idle;
                self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
            }
        }
    }

    /// A key while the question waits for a yes. Anything but a yes is a no.
    pub(super) fn answer(&mut self, code: KeyCode) {
        let act = match std::mem::replace(&mut self.stage, Stage::Idle) {
            Stage::Confirming(act, _) => act,
            Stage::ByHand(command) => {
                if matches!(code, KeyCode::Char('y' | 'Y')) {
                    self.command = Some(command);
                }
                return;
            }
            _ => return,
        };
        if matches!(code, KeyCode::Char('y' | 'Y')) {
            self.make(act);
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
        let made = self.made.take();
        let unsigned = matches!(result, Ok(f) if f.exit == Exit::NeedUntrusted);
        if let Some(Act::File(file)) = &made
            && file.trusted
            && unsigned
        {
            return self.ask_untrusted(file.clone());
        }
        let (text, good) = match why_not(result) {
            Some(text) => (text, false),
            None => (made.as_ref().map(Act::done).unwrap_or_default(), true),
        };
        if let Some(activity) = &mut self.activity {
            activity.finish(text.clone(), good);
        }
        self.notice = Some((text, good));
        // The package manager answers with the repositories of a moment ago right after a
        // change, so what went well is shown from what was done, and only a failure is read.
        if let Some(act) = made.as_ref().filter(|a| a.is_about_repos()) {
            if let Some(repos) = &mut self.repos {
                repos.changed |= good;
            }
            if good && !self.apt() {
                self.show_made(act);
            } else {
                self.read_repos();
            }
        } else if good {
            if let Some(Act::Packages(change)) = &made {
                self.forget_marks(change);
            }
            // What was installed is not what it was: the list is read again.
            self.open = None;
            self.show(self.query.clone());
        }
    }
}
