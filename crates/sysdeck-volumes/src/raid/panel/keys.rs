//! What each key does in the tab.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::{
    RaidPanel,
    forms::{Answer, Confirm, Form, Outcome, describe},
};
use crate::raid::storage::{Action, ArrayGuard, Pinned, Trouble, is_candidate};

/// What a trouble says, in the words of the user.
pub fn words(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoService => t!("no_udisks").into_owned(),
        Trouble::Other(text) => text.clone(),
    }
}

impl RaidPanel {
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
            KeyCode::Char('s') => self.start_or_stop(),
            KeyCode::Char('c') => self.open_sync(),
            KeyCode::Char('a') => self.open_add(),
            KeyCode::Char('r') => self.open_remove(),
            KeyCode::Char('n') => self.open_new(),
            KeyCode::Char('x') => self.ask_delete(),
            _ => {}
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

    fn start_or_stop(&mut self) {
        let Some(array) = self.current() else {
            return;
        };
        let (path, name, running) = (array.path.clone(), array.name.clone(), array.running);
        if running {
            self.confirm = Some(Confirm::Stop { array: path, name });
        } else {
            self.send(Action::Start { array: path });
        }
    }

    fn open_sync(&mut self) {
        let Some(array) = self.current() else {
            return;
        };
        if array.running {
            self.form = Some(Form::sync(&array.path.clone()));
        } else {
            self.notice = Some(t!("not_running").into_owned());
        }
    }

    /// The devices that may be given to an array, as the user reads them.
    fn candidates(&self) -> Vec<(Pinned, String)> {
        let Some(snapshot) = self.snapshot() else {
            return vec![];
        };
        snapshot
            .blocks
            .0
            .iter()
            .filter(|block| is_candidate(&snapshot.blocks, block))
            .map(|block| {
                let what = if block.id_usage.is_empty() {
                    ""
                } else {
                    block.id_type.as_str()
                };
                let pin = Pinned {
                    block: block.path.clone(),
                    device: block.device.clone(),
                    size: block.size,
                };
                (pin, describe(&block.device, block.size, what))
            })
            .collect()
    }

    fn open_add(&mut self) {
        let Some(array) = self.current() else {
            return;
        };
        let path = array.path.clone();
        let running = array.running;
        let candidates = self.candidates();
        if !running {
            self.notice = Some(t!("not_running").into_owned());
        } else if candidates.is_empty() {
            self.notice = Some(t!("no_free_devices").into_owned());
        } else {
            self.form = Some(Form::add(&path, candidates));
        }
    }

    fn open_remove(&mut self) {
        let Some(array) = self.current() else {
            return;
        };
        let members: Vec<(String, String)> = array
            .members
            .iter()
            .filter(|m| m.is_spare() || m.is_faulty())
            .filter_map(|m| {
                Some((
                    m.block.clone()?,
                    format!("{} ({})", m.device, m.states.join(", ")),
                ))
            })
            .collect();
        if members.is_empty() {
            self.notice = Some(t!("nothing_to_remove").into_owned());
        } else {
            self.form = Some(Form::remove(&array.path.clone(), members));
        }
    }

    fn open_new(&mut self) {
        let candidates = self.candidates();
        if candidates.is_empty() {
            self.notice = Some(t!("no_free_devices").into_owned());
        } else {
            self.form = Some(Form::new_array(candidates));
        }
    }

    fn ask_delete(&mut self) {
        let Some(array) = self.current() else {
            return;
        };
        let shown = if array.name.is_empty() {
            array.device.clone()
        } else {
            array.name.clone()
        };
        let question = t!(
            "confirm_delete",
            name = &shown,
            devices = array.members.len()
        );
        let guard = ArrayGuard {
            uuid: array.uuid.clone(),
            level: array.level.clone(),
        };
        let action = Action::Delete {
            array: array.path.clone(),
            guard,
        };
        self.confirm = Some(Confirm::typed(shown, action, &question));
    }
}
