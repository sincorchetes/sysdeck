//! The panel of the calculator for the shell: its keys and its place in the sidebar.

use std::borrow::Cow;

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, PanelView, Shortcut, ShortcutGroup};

use crate::keypad::BASIC;
use crate::keypad::select::Way;
use crate::keys::action_of;
use crate::layout::Hit;
use crate::state::Calculator;
use crate::ui::{Ui, key_of_action};
use crate::{DecimalMark, ID, draw};

pub struct CalcPanel {
    calculator: Calculator,
    ui: Ui,
}

impl CalcPanel {
    pub fn new(mark: DecimalMark) -> Self {
        Self {
            calculator: Calculator::new(mark),
            ui: Ui::default(),
        }
    }

    fn on_key(&mut self, key: KeyEvent) {
        if self.ui.on_keypad() && self.on_keypad(key) {
            return;
        }
        if key.code == KeyCode::Tab && key.modifiers.is_empty() {
            self.ui.switch_zone();
        } else if let Some(action) = action_of(key) {
            // What was typed lights the key that says it.
            self.ui.light(key_of_action(action));
            self.calculator.act(action);
        }
    }

    /// The keys that the keys are for while they have the arrows; the rest is for the line, which
    /// can be typed at any time.
    fn on_keypad(&mut self, key: KeyEvent) -> bool {
        let plain = key.modifiers.is_empty();
        match key.code {
            KeyCode::Up if plain => self.ui.go(Way::Up),
            KeyCode::Down if plain => self.ui.go(Way::Down),
            KeyCode::Left if plain => self.ui.go(Way::Left),
            KeyCode::Right if plain => self.ui.go(Way::Right),
            KeyCode::Enter | KeyCode::Char(' ') if plain => self.press_selected(),
            KeyCode::Esc if plain => self.ui.back_to_line(),
            _ => return false,
        }
        true
    }

    fn press_selected(&mut self) {
        self.press_key(self.ui.selected());
    }

    fn press_key(&mut self, key: usize) {
        if let Some(button) = BASIC.get(key) {
            self.calculator.press(button.press);
            self.ui.light(Some(key));
        }
    }

    /// A key is pressed and becomes the selected one, the answer is copied, and the wheel walks the
    /// history as the arrows do on the line. What is not on a key or the answer does nothing.
    fn on_mouse(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::ScrollUp => self.calculator.older(),
            MouseEventKind::ScrollDown => self.calculator.newer(),
            MouseEventKind::Down(MouseButton::Left) => match self.ui.hit(mouse.column, mouse.row) {
                Some(Hit::Key(key)) => {
                    self.ui.select(key);
                    self.press_key(key);
                }
                Some(Hit::Answer) => self.calculator.copy(),
                // The line of the view is not told on the screen yet (the next step).
                Some(Hit::View) => {}
                None => {}
            },
            _ => {}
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
                Shortcut::new("Tab", t!("key_zone")),
                Shortcut::new("Up/Down/Left/Right", t!("key_keypad_move")),
                Shortcut::new("Enter/Space", t!("key_keypad_press")),
                Shortcut::new("F2", t!("key_view")),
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
        if focus == Focus::Work {
            // The key that was lit goes out with the next one.
            self.ui.light(None);
            self.on_key(key);
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        // The key that was lit goes out with the next event, as with the keyboard.
        self.ui.light(None);
        self.on_mouse(mouse);
        vec![]
    }

    fn take_focus_release(&mut self) -> bool {
        self.calculator.take_release()
    }

    fn take_clipboard(&mut self) -> Option<String> {
        self.calculator.take_copy()
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(frame, area, &self.calculator, &mut self.ui);
    }
}

#[cfg(test)]
mod keypad_tests;
#[cfg(test)]
mod mouse_tests;
#[cfg(test)]
mod tests;
