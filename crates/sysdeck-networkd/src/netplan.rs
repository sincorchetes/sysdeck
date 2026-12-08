//! Managing netplan through `sysdeck-netd`: the interfaces it declares, the changes offered,
//! and the countdown during which a change must be confirmed or is undone.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::netplan::{Change, Interface};
use sysdeck_panel::{FormOutcome, IpForm, OptionForm, OptionOutcome};

mod draw;
mod forms;
pub mod job;

pub use job::{Answer, Request};

use forms::Making;

pub(crate) enum Modal {
    Ip(String, Box<IpForm>),
    Make(Making, OptionForm),
    /// A change waiting for a yes, with its question.
    Confirm(String, Change),
}

#[derive(Default)]
pub struct NetplanView {
    pub(crate) interfaces: Option<Result<Vec<Interface>, String>>,
    pub(crate) cursor: usize,
    pub(crate) modal: Option<Modal>,
    /// Seconds left to confirm the change on trial.
    pub(crate) trial: Option<(u64, u32)>,
    pub(crate) busy: bool,
    pub(crate) note: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Ask(Request),
    Close,
}

impl NetplanView {
    pub(crate) fn rows(&self) -> &[Interface] {
        match &self.interfaces {
            Some(Ok(found)) => found,
            _ => &[],
        }
    }

    fn selected(&self) -> Option<&Interface> {
        self.rows().get(self.cursor)
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Step {
        if self.trial.is_some() {
            return self.trial_key(code);
        }
        if self.modal.is_some() {
            return self.modal_key(code);
        }
        self.note = None;
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => return Step::Close,
            KeyCode::Char('j') | KeyCode::Down => {
                let last = self.rows().len().saturating_sub(1);
                self.cursor = (self.cursor + 1).min(last);
            }
            KeyCode::Char('k') | KeyCode::Up => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Char('r') if !self.busy => return self.ask(Request::Read),
            _ if !self.busy => self.open(code),
            _ => {}
        }
        Step::Stay
    }

    /// While a change is on trial only keeping it or undoing it is offered.
    fn trial_key(&mut self, code: KeyCode) -> Step {
        match code {
            KeyCode::Char('y') if !self.busy => self.ask(Request::Keep),
            KeyCode::Char('n') if !self.busy => self.ask(Request::Undo),
            _ => Step::Stay,
        }
    }

    fn ask(&mut self, request: Request) -> Step {
        self.busy = true;
        Step::Ask(request)
    }

    fn open(&mut self, code: KeyCode) {
        let making = match code {
            KeyCode::Char('v') => Some(Making::Vlan),
            KeyCode::Char('b') => Some(Making::Bridge),
            KeyCode::Char('o') => Some(Making::Bond),
            _ => None,
        };
        if let Some(making) = making {
            self.modal = forms::form(making, self.rows()).map(|f| Modal::Make(making, f));
            if self.modal.is_none() {
                self.note = Some(t!("netplan.nothing_free").into_owned());
            }
            return;
        }
        let Some(interface) = self.selected() else {
            return;
        };
        let name = interface.name.clone();
        match code {
            KeyCode::Enter | KeyCode::Char('e') => {
                let form = IpForm::new(name.clone(), &interface.ip);
                self.modal = Some(Modal::Ip(name, Box::new(form)));
            }
            KeyCode::Char('a') => {
                let on = !interface.enabled;
                let key = if on {
                    "netplan.ask_on"
                } else {
                    "netplan.ask_off"
                };
                let question = t!(key, name = name).into_owned();
                self.modal = Some(Modal::Confirm(question, Change::SetEnabled(name, on)));
            }
            KeyCode::Char('x') if interface.section.is_virtual() => {
                let question = t!("netplan.ask_delete", name = name).into_owned();
                self.modal = Some(Modal::Confirm(question, Change::Delete(name)));
            }
            KeyCode::Char('x') => self.note = Some(t!("netplan.not_virtual").into_owned()),
            _ => {}
        }
    }

    fn modal_key(&mut self, code: KeyCode) -> Step {
        match self.modal.take() {
            Some(Modal::Confirm(_, change)) if code == KeyCode::Char('y') => {
                self.ask(Request::Change(change))
            }
            Some(Modal::Ip(name, mut form)) => match form.handle_key(code) {
                FormOutcome::Open => {
                    self.modal = Some(Modal::Ip(name, form));
                    Step::Stay
                }
                FormOutcome::Cancelled => Step::Stay,
                FormOutcome::Apply(config) => {
                    let change = Change::SetIp(name, Box::new(config));
                    self.ask(Request::Change(change))
                }
            },
            Some(Modal::Make(making, form)) => self.make_key(making, form, code),
            _ => Step::Stay,
        }
    }

    fn make_key(&mut self, making: Making, mut form: OptionForm, code: KeyCode) -> Step {
        let built = |form: &OptionForm, rows: &[Interface]| forms::change(making, form, rows);
        match form.handle_key(code) {
            OptionOutcome::Cancelled => return Step::Stay,
            OptionOutcome::Open => {}
            OptionOutcome::Review => match built(&form, self.rows()) {
                Some(change) => form.ask(t!("netplan.ask_make", name = change.name())),
                None => form.refuse(0, t!("netplan.bad_form")),
            },
            OptionOutcome::Apply => {
                if let Some(change) = built(&form, self.rows()) {
                    return self.ask(Request::Change(change));
                }
            }
        }
        self.modal = Some(Modal::Make(making, form));
        Step::Stay
    }

    pub fn apply(&mut self, answer: Answer) {
        match answer {
            Answer::Read(result) => {
                self.busy = false;
                self.interfaces = Some(result);
                self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
            }
            Answer::Applied(Ok(trial)) => {
                self.busy = false;
                self.trial = Some(trial);
            }
            Answer::Tick(number, left) => self.tick(number, left),
            Answer::Applied(Err(reason)) => self.finished(Err(reason), "netplan.kept"),
            Answer::Kept(result) => self.finished(result, "netplan.kept"),
            Answer::Undone(result) => self.finished(result, "netplan.undone"),
        }
    }

    /// A tick of an earlier trial, or of one already decided, does nothing.
    fn tick(&mut self, number: u64, left: u32) {
        if self.trial.is_none_or(|(current, _)| current != number) {
            return;
        }
        if left == 0 {
            // The service undoes it by itself.
            self.finished(Ok(()), "netplan.undone");
        } else {
            self.trial = Some((number, left));
        }
    }

    fn finished(&mut self, result: Result<(), String>, done: &str) {
        self.trial = None;
        self.busy = false;
        self.note = Some(match result {
            Ok(()) => t!(done).into_owned(),
            Err(reason) => t!("failed", reason = reason).into_owned(),
        });
    }
}

#[cfg(test)]
mod tests;
