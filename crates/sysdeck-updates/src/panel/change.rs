//! A change, from the key that asks for it to how it ended: simulated, asked for a yes, made and
//! told while it is made.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_packagekit::{Error, Finished, Package, PackageId, Plan, Restart};
use sysdeck_packagekit_view::{Activity, Asked, why_not};

use super::{Confirm, Stage, UpdatesPanel};
use crate::{
    job::{Request, Work},
    model::worst_restart,
};

impl UpdatesPanel {
    pub(super) fn start_update(&mut self) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
            return;
        }
        let ids = self.targets();
        if ids.is_empty() {
            return;
        }
        if self.send(Request::Plan(ids.clone())) {
            self.stage = Stage::Planning(ids);
        }
    }

    pub(super) fn start_refresh(&mut self) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
        } else if self.send(Request::Refresh) {
            self.work(Work::Refresh, t!("activity_refresh").into_owned());
        }
    }

    fn work(&mut self, work: Work, title: String) {
        self.stage = Stage::Working(work);
        self.activity = Some(Activity::new(title));
    }

    /// A key while the question waits for a yes. Anything but a yes is a no.
    pub(super) fn answer(&mut self, code: KeyCode) {
        let Stage::Confirming(confirm) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            return;
        };
        if matches!(code, KeyCode::Char('y' | 'Y')) {
            let title = t!("activity_update", count = confirm.ids.len()).into_owned();
            if self.send(Request::Apply(confirm.ids)) {
                self.work(Work::Update, title);
                self.restart_asked = (confirm.restart, confirm.restart_unknown);
            }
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

    pub(super) fn take_plan(&mut self, ids: &[PackageId], result: Result<Vec<Package>, Error>) {
        let Stage::Planning(asked) = &self.stage else {
            return;
        };
        if asked != ids {
            return;
        }
        match result {
            Ok(packages) => {
                let chosen = self.updates.iter().filter(|u| ids.contains(u.id()));
                let (restart, restart_unknown) = worst_restart(chosen);
                self.stage = Stage::Confirming(Confirm {
                    ids: ids.to_vec(),
                    plan: Plan::of(&packages),
                    restart,
                    restart_unknown,
                });
            }
            Err(error) => {
                self.stage = Stage::Idle;
                self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
            }
        }
    }

    pub(super) fn take_done(&mut self, work: Work, result: Result<Finished, Error>) {
        self.stage = Stage::Idle;
        let (text, good) = match why_not(&result) {
            Some(text) => (text, false),
            None => match work {
                Work::Refresh => (t!("refreshed").into_owned(), true),
                Work::Update => (done_text(self.restart_asked), true),
            },
        };
        if let Some(activity) = &mut self.activity {
            activity.finish(text.clone(), good);
        }
        self.notice = Some((text, good));
    }
}

/// What is said when the updates were made: and a restart, if one is or may be needed.
fn done_text((restart, unknown): (Restart, bool)) -> String {
    match restart {
        Restart::None if unknown => t!("done_unknown"),
        Restart::None => t!("done"),
        Restart::Application => t!("done_app"),
        Restart::Session => t!("done_session"),
        Restart::System => t!("done_system"),
    }
    .into_owned()
}
