//! A menu over a fixed list of choices for one process or unit: pick one, confirm it.
//! Acting on it is up to the panel. The choices are signals, nicenesses or actions on a
//! unit; the words are theirs.

use std::fmt::Debug;

use crossterm::event::KeyCode;
use sysdeck_core::host::{priority::Nice, signal::Signal};

/// What a menu offers: a fixed list, in the order it is shown, and the words around it.
pub trait Choice: Copy + PartialEq + 'static {
    /// What the menu is about: the process or the unit the choice will act on.
    type Target: Clone + Debug + Eq;

    /// What the menu offers for `target`, in the order it is shown.
    fn choices(target: &Self::Target) -> Vec<Self>;

    fn needs_confirmation(self) -> bool;
    /// The row of the list for this choice.
    fn label(self) -> String;
    fn title(target: &Self::Target) -> String;
    /// The question asked before acting on `self` for `target`.
    fn question(self, target: &Self::Target) -> String;
    fn help_choose() -> String;
    fn help_confirm() -> String;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<T> {
    Choosing,
    /// Waiting for a yes or a no to this choice.
    Confirming(T),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu<T: Choice> {
    pub target: T::Target,
    /// What the menu offers: [`Choice::choices`] of its target.
    pub items: Vec<T>,
    /// The highlighted entry of `items`.
    pub selected: usize,
    pub step: Step<T>,
}

pub type SignalMenu = Menu<Signal>;
pub type NiceMenu = Menu<Nice>;

/// What a key did to the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key<T> {
    Nothing,
    Close,
    Send(T),
}

impl<T: Choice> Menu<T> {
    /// A menu for `target`, on the first choice.
    pub fn new(target: T::Target) -> Self {
        Self {
            items: T::choices(&target),
            target,
            selected: 0,
            step: Step::Choosing,
        }
    }

    pub fn highlighted(&self) -> T {
        self.items[self.selected]
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Key<T> {
        match self.step {
            Step::Choosing => self.choose(code),
            Step::Confirming(choice) => self.confirm(code, choice),
        }
    }

    fn choose(&mut self, code: KeyCode) -> Key<T> {
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.items.len() - 1);
            }
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Enter => {
                let choice = self.highlighted();
                if !choice.needs_confirmation() {
                    return Key::Send(choice);
                }
                self.step = Step::Confirming(choice);
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('q' | 'h') => return Key::Close,
            _ => {}
        }
        Key::Nothing
    }

    fn confirm(&mut self, code: KeyCode, choice: T) -> Key<T> {
        match code {
            KeyCode::Char('y') | KeyCode::Enter => Key::Send(choice),
            KeyCode::Char('n') | KeyCode::Esc => {
                self.step = Step::Choosing;
                Key::Nothing
            }
            _ => Key::Nothing,
        }
    }
}

#[cfg(test)]
mod tests;
