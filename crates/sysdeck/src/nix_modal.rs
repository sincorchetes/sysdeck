//! The NixOS modal: opened with `#` over whatever is on screen, it shows the lines of a NixOS
//! configuration that match what the selected panel shows, to read and to copy with `y`. It
//! writes nothing to disk: the only way out of it is the clipboard, by the user's key.

use crossterm::event::KeyCode;
use sysdeck_panel::Scroll;

#[derive(Debug, Default)]
pub struct NixModal {
    open: bool,
    /// What the panel said, or `None` when it has no such configuration.
    text: Option<String>,
    /// What the panel says in place of the text, when it has no text and a reason to give.
    note: Option<String>,
    copied: bool,
    /// What the user asked to copy, until the host terminal is given it.
    to_copy: Option<String>,
    scroll: Scroll,
}

impl NixModal {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn is_copied(&self) -> bool {
        self.copied
    }

    pub fn open(&mut self, text: Option<String>, note: Option<String>) {
        self.note = note;
        self.open = true;
        self.text = text;
        self.copied = false;
        self.to_copy = None;
        self.scroll.reset();
    }

    /// A key while it is open: `y` or `c` ask to copy the text, the keys that go back close
    /// it, the scrolling keys scroll it, and nothing reaches what is under it.
    pub fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('y' | 'c') => {
                self.copied = self.text.is_some();
                self.to_copy = self.text.clone();
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('#' | 'q' | 'h') => self.open = false,
            other => {
                self.scroll.handle_key(other);
            }
        }
    }

    /// The text to copy, once, if the user asked.
    pub fn take_copy(&mut self) -> Option<String> {
        self.to_copy.take()
    }

    pub fn scroll_mut(&mut self) -> &mut Scroll {
        &mut self.scroll
    }
}

#[cfg(test)]
mod tests;
