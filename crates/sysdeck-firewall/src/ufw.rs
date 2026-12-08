//! Managing ufw's rules through `sysdeck-ufwd`: what is shown and what each key does. Every
//! request comes from a key press, so the service may ask for the password.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::ufw::{ACTIONS, DIRECTIONS, Invalid, NewRule, PROTOCOLS, lets_ssh_in};
use sysdeck_panel::{Load, OptionForm, OptionOutcome, OptionRow};

mod draw;
pub mod job;

pub use job::{Answer, Failure, Request};

const PORT: usize = 2;
const PROTOCOL: usize = 3;
const FROM: usize = 4;

pub(crate) enum Modal {
    Add(OptionForm),
    Delete(String),
    Reload,
}

pub struct UfwView {
    pub(crate) rules: Load<Vec<String>, Failure>,
    pub(crate) cursor: usize,
    pub(crate) modal: Option<Modal>,
    pub(crate) busy: bool,
    pub(crate) note: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Ask(Request),
    Close,
}

impl Default for UfwView {
    fn default() -> Self {
        Self {
            rules: Load::Loading,
            cursor: 0,
            modal: None,
            busy: false,
            note: None,
        }
    }
}

fn form() -> OptionForm {
    let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect();
    let digits = |c: char| c.is_ascii_digit() || c == ':' || c == '-';
    let address = |c: char| c.is_ascii_hexdigit() || ".:/".contains(c);
    OptionForm::new(
        t!("ufw.add_title"),
        vec![
            OptionRow::choice(t!("ufw.action"), words(&ACTIONS), 0),
            OptionRow::choice(t!("ufw.direction"), words(&DIRECTIONS), 0),
            OptionRow::text(t!("ufw.port"), "", digits, 11, t!("ufw.port_hint")),
            OptionRow::choice(t!("ufw.protocol"), words(&PROTOCOLS), 0),
            OptionRow::text(t!("ufw.from"), "", address, 49, t!("ufw.anywhere")),
        ],
    )
}

fn rule_of(form: &OptionForm) -> Result<NewRule, Invalid> {
    NewRule::parse(
        ACTIONS[form.chosen(0)],
        DIRECTIONS[form.chosen(1)],
        form.typed(PORT),
        PROTOCOLS[form.chosen(PROTOCOL)],
        form.typed(FROM),
    )
}

impl UfwView {
    pub fn handle_key(&mut self, code: KeyCode) -> Step {
        if self.modal.is_some() {
            return self.modal_key(code);
        }
        self.note = None;
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => return Step::Close,
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::Char('r') if !self.busy => {
                self.rules = Load::Loading;
                return Step::Ask(Request::List);
            }
            KeyCode::Char('n') if !self.busy => self.modal = Some(Modal::Add(form())),
            KeyCode::Char('x') if !self.busy => {
                self.modal = self.selected().map(Modal::Delete);
            }
            KeyCode::Char('R') if !self.busy => self.modal = Some(Modal::Reload),
            _ => {}
        }
        Step::Stay
    }

    fn rules(&self) -> &[String] {
        match &self.rules {
            Load::Ready(rules) => rules,
            _ => &[],
        }
    }

    fn selected(&self) -> Option<String> {
        self.rules().get(self.cursor).cloned()
    }

    fn move_cursor(&mut self, delta: isize) {
        let last = self.rules().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    fn modal_key(&mut self, code: KeyCode) -> Step {
        let yes = code == KeyCode::Char('y');
        match self.modal.take() {
            Some(Modal::Add(form)) => return self.form_key(form, code),
            Some(Modal::Delete(rule)) if yes => return self.ask(Request::Delete(rule)),
            Some(Modal::Reload) if yes => return self.ask(Request::Reload),
            _ => {}
        }
        Step::Stay
    }

    fn ask(&mut self, request: Request) -> Step {
        self.busy = true;
        self.note = Some(t!("ufw.applying").into_owned());
        Step::Ask(request)
    }

    fn form_key(&mut self, mut form: OptionForm, code: KeyCode) -> Step {
        match form.handle_key(code) {
            OptionOutcome::Cancelled => return Step::Stay,
            OptionOutcome::Open => {}
            OptionOutcome::Review => match rule_of(&form) {
                Ok(rule) => form.ask(add_question(&rule)),
                Err(part) => refuse(&mut form, part),
            },
            OptionOutcome::Apply => {
                if let Ok(rule) = rule_of(&form) {
                    return self.ask(Request::Add(rule));
                }
            }
        }
        self.modal = Some(Modal::Add(form));
        Step::Stay
    }

    pub fn apply(&mut self, answer: Answer) {
        self.busy = false;
        match answer {
            Answer::Rules { changed, result } => match result {
                Ok(rules) => {
                    self.cursor = self.cursor.min(rules.len().saturating_sub(1));
                    self.rules = Load::Ready(rules);
                    self.note = changed.then(|| t!("ufw.done").into_owned());
                }
                // A change that failed leaves the list as it was read.
                Err(failure) if changed => self.note = Some(draw::failure_text(&failure)),
                Err(failure) => {
                    self.note = None;
                    self.rules = Load::Failed(failure);
                }
            },
            Answer::Reloaded(result) => {
                self.note = Some(match result {
                    Ok(()) => t!("ufw.reloaded").into_owned(),
                    Err(failure) => draw::failure_text(&failure),
                });
            }
        }
    }
}

fn add_question(rule: &NewRule) -> String {
    let command = format!("ufw {}", rule.args().join(" "));
    if rule.shuts_ssh_out() {
        t!("ufw.ask_add_ssh", command = command).into_owned()
    } else {
        t!("ufw.ask_add", command = command).into_owned()
    }
}

fn delete_question(rule: &str) -> String {
    if lets_ssh_in(rule) {
        t!("ufw.ask_delete_ssh", rule = rule).into_owned()
    } else {
        t!("ufw.ask_delete", rule = rule).into_owned()
    }
}

fn refuse(form: &mut OptionForm, part: Invalid) {
    let (row, key) = match part {
        Invalid::Action => (0, "ufw.bad_choice"),
        Invalid::Direction => (1, "ufw.bad_choice"),
        Invalid::Port => (PORT, "ufw.bad_port"),
        Invalid::Protocol => (PROTOCOL, "ufw.bad_protocol"),
        Invalid::Source => (FROM, "ufw.bad_from"),
    };
    form.refuse(row, t!(key));
}

#[cfg(test)]
mod tests;
