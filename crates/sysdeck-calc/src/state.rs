//! What the calculator holds and what its keys do to it. Nothing here draws or reads a key: the
//! panel does, and this is tried alone.

use crate::history::{Entry, History};
use crate::{Angle, CalcError, DecimalMark, Env, MAX_INPUT_CHARS, display, evaluate};

pub use science::View;

/// The signs that need a number on their left: typed on an empty line, they go on from `ans`. The
/// minus is not one of them, as it can start a number.
const CONTINUES: [char; 7] = ['+', '*', '/', '^', '×', '÷', '!'];

#[cfg(test)]
mod result_tests;
mod science;
#[cfg(test)]
mod science_tests;

pub struct Calculator {
    input: String,
    history: History,
    /// While the history is browsed with the arrows: how many steps back the line typed comes from.
    recall: Option<usize>,
    /// The last result, for `ans`.
    ans: f64,
    angle: Angle,
    /// What is kept in the memory, for `mem`; the keys of the scientific view change it.
    memory: f64,
    view: View,
    mark: DecimalMark,
    /// What the last `Enter` could not calculate, until the next key.
    error: Option<CalcError>,
    /// What the last `Enter` gave, as it is read, until the next key that is not an `Enter` on an
    /// empty line: the line is empty, and the result stays in sight.
    on_show: Option<String>,
    /// The text to give to the clipboard of the terminal, until the shell takes it.
    to_copy: Option<String>,
    /// What was copied, to say it until the next key.
    copied: Option<String>,
    release_focus: bool,
}

impl Calculator {
    pub fn new(mark: DecimalMark) -> Self {
        Self {
            input: String::new(),
            history: History::default(),
            recall: None,
            ans: 0.0,
            angle: Angle::default(),
            memory: 0.0,
            view: View::default(),
            mark,
            error: None,
            on_show: None,
            to_copy: None,
            copied: None,
            release_focus: false,
        }
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn error(&self) -> Option<&CalcError> {
        self.error.as_ref()
    }

    pub fn copied(&self) -> Option<&str> {
        self.copied.as_deref()
    }

    /// The mark that starts the decimals of what is typed, as the language writes it.
    pub fn decimal_char(&self) -> char {
        match self.mark {
            DecimalMark::Dot => '.',
            DecimalMark::Comma => ',',
        }
    }

    /// The result of the last `Enter`, while nothing else was done.
    pub fn on_show(&self) -> Option<&str> {
        self.on_show.as_deref()
    }

    /// The result of what is typed, if it is an expression that has one: shown as the user reads it.
    pub fn live(&self) -> Option<String> {
        display(self.live_value()?, self.mark)
    }

    /// The same, as the number.
    pub fn live_value(&self) -> Option<f64> {
        if self.input.trim().is_empty() {
            return None;
        }
        evaluate(&self.input, &self.env()).ok()
    }

    fn env(&self) -> Env {
        Env {
            angle: self.angle,
            ans: self.ans,
            memory: self.memory,
        }
    }

    /// Whatever a key changes, what was said about the one before is no longer said.
    fn touched(&mut self) {
        self.error = None;
        self.copied = None;
        self.on_show = None;
    }

    pub fn type_char(&mut self, c: char) {
        self.touched();
        self.recall = None;
        if self.input.is_empty() && CONTINUES.contains(&c) && !self.history.is_empty() {
            // An operator with nothing on its left goes on from the last result.
            self.input.push_str("ans");
        }
        if !c.is_control() && self.input.chars().count() < MAX_INPUT_CHARS {
            self.input.push(c);
        }
    }

    pub fn backspace(&mut self) {
        self.touched();
        self.recall = None;
        self.input.pop();
    }

    pub fn clear_line(&mut self) {
        self.touched();
        self.recall = None;
        self.input.clear();
    }

    /// `Esc`: clears the line; with nothing to clear, asks to go back to the list of modules.
    pub fn escape(&mut self) {
        if self.input.is_empty() {
            self.touched();
            self.release_focus = true;
        } else {
            self.clear_line();
        }
    }

    /// `Enter`: calculates what is typed. A result goes to the history and the line is left empty
    /// for the next one; a mistake is said and the line stays, to be mended.
    pub fn submit(&mut self) {
        let on_show = self.on_show.take();
        self.touched();
        if self.input.trim().is_empty() {
            // Nothing to calculate: what was in sight stays.
            self.on_show = on_show;
            return;
        }
        let value = evaluate(&self.input, &self.env());
        let shown = value
            .as_ref()
            .ok()
            .and_then(|value| display(*value, self.mark));
        match (value, shown) {
            (Ok(value), Some(shown)) => {
                self.on_show = Some(shown.clone());
                self.history.push(Entry {
                    expression: std::mem::take(&mut self.input),
                    shown,
                });
                self.ans = value;
                self.recall = None;
            }
            (Err(error), _) => self.error = Some(error),
            // A finite number always has text; a value that has none is not one.
            (Ok(_), None) => self.error = Some(CalcError::Domain),
        }
    }

    /// Up: the calculation before the one on the line.
    pub fn older(&mut self) {
        self.touched();
        let next = self.recall.map_or(0, |steps| steps + 1);
        if let Some(entry) = self.history.back(next) {
            self.input = entry.expression.clone();
            self.recall = Some(next);
        }
    }

    /// Down: the calculation after it, and at the end an empty line.
    pub fn newer(&mut self) {
        self.touched();
        match self.recall {
            None => {}
            Some(steps) => match steps.checked_sub(1) {
                Some(newer) => {
                    self.input = self
                        .history
                        .back(newer)
                        .map(|entry| entry.expression.clone())
                        .unwrap_or_default();
                    self.recall = Some(newer);
                }
                None => {
                    self.input.clear();
                    self.recall = None;
                }
            },
        }
    }

    /// `Ctrl-Y`: the result on the line, or else the last one calculated, for the clipboard.
    pub fn copy(&mut self) {
        self.touched();
        let text = self
            .live()
            .or_else(|| self.history.back(0).map(|entry| entry.shown.clone()));
        if let Some(text) = text {
            self.copied = Some(text.clone());
            self.to_copy = Some(text);
        }
    }

    /// The text to copy, once. Reading it clears it.
    pub fn take_copy(&mut self) -> Option<String> {
        self.to_copy.take()
    }

    /// Whether `Esc` asked to go back to the list of modules. Reading it clears the request.
    pub fn take_release(&mut self) -> bool {
        std::mem::take(&mut self.release_focus)
    }
}

#[cfg(test)]
mod tests;
