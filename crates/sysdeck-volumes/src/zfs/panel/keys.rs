//! What each key does in the tab, depending on the line the cursor is on.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::zfs::{
    Request,
    listing::{Dataset, Pool, Snapshot as Taken},
};

use super::{
    ZfsPanel,
    forms::{Form, Outcome},
};
use crate::{
    candidates::offered,
    confirm::{Answer, Confirm},
    storage::Trouble,
    zfs::model::{Action, Row},
};

/// What a trouble says, in the words of the user.
pub fn words(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoService => t!("zfs_no_service").into_owned(),
        Trouble::Other(text) => text.clone(),
    }
}

/// What the cursor is on, copied so that the panel can be changed.
enum Target {
    Pool(Pool),
    Dataset(Dataset),
    Taken(Taken),
}

impl ZfsPanel {
    pub(super) fn press(&mut self, code: KeyCode) {
        if self.form.is_some() {
            self.answer_form(code);
            return;
        }
        if self.confirm.is_some() {
            self.answer_confirm(code);
            return;
        }
        self.notice = None;
        self.info = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Char('n') => self.open_new_pool(),
            KeyCode::Char('m') => {
                self.send(Action::MountAll);
            }
            KeyCode::Char('r') => {
                self.send(Action::Refresh);
            }
            KeyCode::Char(key) => self.act_on_line(key),
            _ => {}
        }
    }

    fn target(&self) -> Option<Target> {
        let snapshot = self.snapshot()?;
        Some(match self.current()? {
            Row::Pool(at) => Target::Pool(snapshot.pool(at)?.clone()),
            Row::Dataset(at) => Target::Dataset(snapshot.dataset(at)?.clone()),
            Row::Snapshot(at) => Target::Taken(snapshot.taken(at)?.clone()),
        })
    }

    fn act_on_line(&mut self, key: char) {
        match (self.target(), key) {
            (Some(Target::Pool(pool)), 's') => self.scrub(&pool),
            (Some(Target::Pool(pool)), 'e') => self.ask_export(&pool),
            (Some(Target::Pool(pool)), 'd') => self.form = Some(Form::new_dataset(&pool.name)),
            (Some(Target::Dataset(set)), 'd') => self.form = Some(Form::new_dataset(&set.name)),
            (Some(Target::Dataset(set)), 't') => {
                self.form = Some(Form::snapshot(&set.name, &set.guid))
            }
            (Some(Target::Dataset(set)), 'p') => {
                self.form = Some(Form::property(&set.name, &set.guid))
            }
            (Some(Target::Dataset(set)), 'l') if set.is_locked() => {
                self.form = Some(Form::load_key(&set.name, &set.guid))
            }
            (Some(Target::Dataset(set)), 'u') if set.is_encrypted() => self.ask_unload(&set),
            (Some(Target::Dataset(set)), 'x') => {
                self.ask_destroy("destroy-dataset", &set.name, &set.guid)
            }
            (Some(Target::Taken(taken)), 'x') => {
                self.ask_destroy("destroy-snapshot", &taken.name, &taken.guid)
            }
            _ => {}
        }
    }

    /// Sends what the words make, or says that it cannot be asked.
    fn request(&mut self, fields: &[&str]) -> Option<Request> {
        let request = Request::from_fields(fields).ok();
        if request.is_none() {
            self.notice = Some(t!("zfs_not_allowed").into_owned());
        }
        request
    }

    fn scrub(&mut self, pool: &Pool) {
        let verb = if pool.scan.contains("in progress") {
            "scrub-stop"
        } else {
            "scrub"
        };
        if let Some(request) = self.request(&[verb, &pool.name, &pool.guid]) {
            self.send(Action::Run(request));
        }
    }

    fn ask_export(&mut self, pool: &Pool) {
        let Some(request) = self.request(&["export", &pool.name, &pool.guid]) else {
            return;
        };
        let question = t!("zfs_confirm_export", name = &pool.name).into_owned();
        self.confirm = Some(Confirm::yes(question, Action::Run(request)));
    }

    fn ask_unload(&mut self, set: &Dataset) {
        let Some(request) = self.request(&["unload-key", &set.name, &set.guid]) else {
            return;
        };
        let question = t!("zfs_confirm_unload", name = &set.name).into_owned();
        self.confirm = Some(Confirm::yes(question, Action::Run(request)));
    }

    fn ask_destroy(&mut self, verb: &str, name: &str, guid: &str) {
        let Some(request) = self.request(&[verb, name, guid]) else {
            return;
        };
        let question = t!("zfs_confirm_destroy", name = name);
        self.confirm = Some(Confirm::typed(
            name.to_owned(),
            Action::Run(request),
            &question,
        ));
    }

    fn open_new_pool(&mut self) {
        let candidates = self
            .snapshot()
            .map(|s| offered(&s.blocks))
            .unwrap_or_default();
        if candidates.is_empty() {
            self.notice = Some(t!("no_free_devices").into_owned());
        } else {
            self.form = Some(Form::new_pool(candidates));
        }
    }

    fn answer_form(&mut self, code: KeyCode) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.form = None,
            Outcome::Send(action) => {
                self.form = None;
                self.send(action);
            }
            Outcome::Confirm(confirm) => {
                self.form = None;
                self.confirm = Some(confirm);
            }
        }
    }

    fn answer_confirm(&mut self, code: KeyCode) {
        let Some(confirm) = self.confirm.as_mut() else {
            return;
        };
        match confirm.handle_key(code) {
            Answer::Open => {}
            Answer::Cancelled => self.confirm = None,
            Answer::Wrong => {
                self.confirm = None;
                self.notice = Some(t!("confirm_wrong").into_owned());
            }
            Answer::Send(action) => {
                self.confirm = None;
                self.send(action);
            }
        }
    }
}
