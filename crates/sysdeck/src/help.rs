//! The help modal: opened with `?` over whatever is on screen, it lists every key of the
//! selected panel and of the shell. The line at the bottom stays; this is the whole list.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{Scroll, Shortcut, ShortcutGroup};

#[derive(Debug, Default)]
pub struct HelpModal {
    open: bool,
    scroll: Scroll,
}

impl HelpModal {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens it at the top of the list.
    pub fn open(&mut self) {
        self.open = true;
        self.scroll.reset();
    }

    /// A key while it is open: the ones that go back close it, the scrolling keys scroll
    /// the list, and nothing reaches what is under it.
    pub fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('?' | 'q' | 'h') => self.open = false,
            other => {
                self.scroll.handle_key(other);
            }
        }
    }

    pub fn scroll_mut(&mut self) -> &mut Scroll {
        &mut self.scroll
    }
}

/// The keys of the shell itself, which work whichever panel is selected.
pub fn shell_group() -> ShortcutGroup {
    ShortcutGroup::new(
        t!("help_modal.shell.title"),
        vec![
            Shortcut::new("?", t!("help_modal.shell.help")),
            Shortcut::new("↑/k ↓/j", t!("help_modal.shell.choose")),
            Shortcut::new("b", t!("help_modal.shell.fold")),
            Shortcut::new("c", t!("help_modal.shell.calendar")),
            Shortcut::new("Ctrl+B m", t!("help_modal.shell.terminal")),
            Shortcut::new("#", t!("help_modal.shell.nixos")),
            Shortcut::new("Enter/l", t!("help_modal.shell.open")),
            Shortcut::new("Esc/h/←", t!("help_modal.shell.back")),
            Shortcut::new("q", t!("help_modal.shell.quit")),
        ],
    )
}

/// What the modal lists for a panel titled `title` that says `own`: its groups, then the
/// shell's. A panel that says nothing gets a line that says so, not a hole.
pub fn groups(title: &str, own: Vec<ShortcutGroup>) -> Vec<ShortcutGroup> {
    let mut groups = own;
    if groups.is_empty() {
        groups.push(ShortcutGroup::new(
            title,
            vec![Shortcut::new("", t!("help_modal.none"))],
        ));
    }
    groups.push(shell_group());
    groups
}

#[cfg(test)]
mod tests;
