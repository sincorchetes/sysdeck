//! The panel of the calculator for the shell: its keys and its place in the sidebar.

use std::borrow::Cow;

use crossterm::event::KeyEvent;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, PanelView, Shortcut, ShortcutGroup};

use crate::keys::action_of;
use crate::state::Calculator;
use crate::{DecimalMark, ID, draw};

pub struct CalcPanel {
    calculator: Calculator,
}

impl CalcPanel {
    pub fn new(mark: DecimalMark) -> Self {
        Self {
            calculator: Calculator::new(mark),
        }
    }
}

/// The mark that the catalog of the language says: `.` or `,`; anything else is the dot.
pub fn mark_of(text: &str) -> DecimalMark {
    if text.trim() == "," {
        DecimalMark::Comma
    } else {
        DecimalMark::Dot
    }
}

impl PanelView for CalcPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f1ec}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_title"),
            vec![
                Shortcut::new("Enter", t!("key_calculate")),
                Shortcut::new("Up/Down", t!("key_history")),
                Shortcut::new("Ctrl-Y", t!("key_copy")),
                Shortcut::new("Ctrl-U", t!("key_clear_line")),
                Shortcut::new("Tab", t!("key_view")),
                Shortcut::new("Ctrl-T", t!("key_angle")),
                Shortcut::new("Ctrl-P/Ctrl-N", t!("key_memory")),
                Shortcut::new("Ctrl-K", t!("key_memory_clear")),
                Shortcut::new("Esc", t!("key_escape")),
            ],
        )]
    }

    /// The line is text: every key is for it, even `q` and `Esc`.
    fn captures_text(&self) -> bool {
        true
    }

    fn handle_key_event(&mut self, key: KeyEvent, focus: Focus) -> Vec<Job> {
        if focus == Focus::Work
            && let Some(action) = action_of(key)
        {
            self.calculator.act(action);
        }
        vec![]
    }

    fn take_focus_release(&mut self) -> bool {
        self.calculator.take_release()
    }

    fn take_clipboard(&mut self) -> Option<String> {
        self.calculator.take_copy()
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(frame, area, &self.calculator);
    }
}

#[cfg(test)]
mod tests;
