//! The state and the keys of the panel.

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Message as Any, PanelView, Shortcut, ShortcutGroup};

use crate::{ID, bus::Logind, draw, job, job::Message, model::Choice};

pub struct SessionPanel<L: Logind> {
    logind: L,
    /// What the machine can do, in the order of the menu.
    pub(crate) choices: Vec<Choice>,
    pub(crate) cursor: usize,
    /// What the user is being asked to confirm. It is what is done on `y`, not whatever the
    /// cursor is on by then.
    pub(crate) asking: Option<Choice>,
    pub(crate) note: Option<String>,
    done: bool,
}

impl<L: Logind> SessionPanel<L> {
    pub fn new(logind: L) -> Self {
        Self {
            logind,
            choices: Choice::ALL.to_vec(),
            cursor: 0,
            asking: None,
            note: None,
            done: false,
        }
    }

    fn choose(&mut self, choice: Choice) -> Vec<Job> {
        self.note = None;
        if choice.asks_first() {
            self.asking = Some(choice);
            return vec![];
        }
        vec![job::run(self.logind.clone(), choice)]
    }

    fn answer(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(choice) = self.asking.take() else {
            return vec![];
        };
        if code == KeyCode::Char('y') {
            return vec![job::run(self.logind.clone(), choice)];
        }
        vec![]
    }

    fn move_by(&mut self, step: isize) {
        let last = self.choices.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(step).min(last);
    }

    /// The menu's number `1` to `6`, if that one is offered.
    fn by_number(&self, digit: char) -> Option<Choice> {
        let at = usize::try_from(digit.to_digit(10)?).ok()?.checked_sub(1)?;
        let choice = *Choice::ALL.get(at)?;
        self.choices.contains(&choice).then_some(choice)
    }
}

impl<L: Logind> PanelView for SessionPanel<L> {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f011}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_session"),
            vec![
                Shortcut::new("j/k", t!("key_move")),
                Shortcut::new("Enter", t!("key_choose")),
                Shortcut::new("1-6", t!("key_numbers")),
                Shortcut::new("y", t!("key_yes")),
                Shortcut::new("n", t!("key_no")),
            ],
        )]
    }

    fn on_open(&mut self) -> Vec<Job> {
        vec![job::read(self.logind.clone())]
    }

    /// While a question is open, any key answers it, `Esc` and `q` included.
    fn captures_text(&self) -> bool {
        self.asking.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.asking.is_some() {
            return self.answer(code);
        }
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::Enter => {
                if let Some(choice) = self.choices.get(self.cursor).copied() {
                    return self.choose(choice);
                }
            }
            KeyCode::Char(digit) => {
                if let Some(choice) = self.by_number(digit) {
                    return self.choose(choice);
                }
            }
            _ => {}
        }
        vec![]
    }

    fn take_launched(&mut self) -> bool {
        std::mem::take(&mut self.done)
    }

    fn apply(&mut self, message: Any) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Available(choices) => {
                self.choices = choices;
                self.cursor = self.cursor.min(self.choices.len().saturating_sub(1));
            }
            Message::Done(_, Ok(())) => self.done = true,
            Message::Done(_, Err(error)) => {
                self.note = Some(t!("failed", error = error).into_owned())
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
