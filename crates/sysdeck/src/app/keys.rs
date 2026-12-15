//! The keys the shell takes before any panel sees them.

use super::*;

impl App {
    /// Applies a key press. While the password prompt is on screen it takes every key,
    /// and while the help modal is, it takes them next. Otherwise the shell takes `?`,
    /// quitting, moving between the sidebar and the work area, and choosing a panel; any
    /// other key goes to the selected panel. A panel that is taking typed text gets every
    /// key while it has the focus, `?` included: there it is text.
    /// Returns the work to start.
    pub fn handle_key(&mut self, code: KeyCode) -> Vec<Job> {
        if self.prompt.handle_key(prompt_key(code)) {
            return vec![];
        }
        if self.nix.is_open() {
            self.nix_key(code);
            return vec![];
        }
        if self.help.is_open() {
            self.help.handle_key(code);
            return vec![];
        }
        if self.calendar.is_open() {
            self.calendar.handle_key(code);
            return vec![];
        }
        if self.focus == Focus::Work
            && let Some(panel) = self.selected_panel_mut().filter(|p| p.captures_text())
        {
            return panel.handle_key(code, Focus::Work);
        }
        if code == KeyCode::Char('#') {
            self.open_nix();
            return vec![];
        }
        if code == KeyCode::Char('?') {
            self.help.open();
            return vec![];
        }
        match (self.focus, code) {
            (_, KeyCode::Char('q')) | (Focus::Sidebar, KeyCode::Esc) => self.quit(),
            (Focus::Sidebar, KeyCode::Down | KeyCode::Char('j')) => {
                self.next();
                return self.open_selected();
            }
            (Focus::Sidebar, KeyCode::Up | KeyCode::Char('k')) => {
                self.prev();
                return self.open_selected();
            }
            (Focus::Sidebar, KeyCode::Char('b')) => {
                self.toggle_fold();
                return self.remember_fold();
            }
            (Focus::Sidebar, KeyCode::Char('c')) => self.calendar.open(clock::today()),
            (Focus::Sidebar, KeyCode::Enter | KeyCode::Right | KeyCode::Char('l')) => {
                if !self.panels.is_empty() {
                    self.focus = Focus::Work;
                }
            }
            (Focus::Work, KeyCode::Esc | KeyCode::Left | KeyCode::Char('h'))
                if self.in_launcher() =>
            {
                self.quit();
            }
            (Focus::Work, KeyCode::Esc | KeyCode::Left | KeyCode::Char('h')) => {
                self.focus = Focus::Sidebar;
            }
            (focus, code) => {
                return self
                    .selected_panel_mut()
                    .map(|panel| panel.handle_key(code, focus))
                    .unwrap_or_default();
            }
        }
        vec![]
    }

    /// A key press with its modifiers. A panel that is taking over the keyboard gets the
    /// whole event, so it can forward `Ctrl+C` and the like; anything else is handled as
    /// a plain key, since only the panels that capture text care about modifiers.
    pub fn handle_key_event(&mut self, key: KeyEvent) -> Vec<Job> {
        let mut jobs = self.route_key_event(key);
        jobs.extend(self.hand_over());
        jobs
    }

    fn route_key_event(&mut self, key: KeyEvent) -> Vec<Job> {
        let captured = self.focus == Focus::Work
            && !self.prompt.is_active()
            && !self.help.is_open()
            && !self.nix.is_open()
            && !self.calendar.is_open()
            && self.selected_panel_mut().is_some_and(|p| p.captures_text());
        if !captured {
            let chord = self.terminal_chord(key);
            return chord.unwrap_or_else(|| self.handle_key(key.code));
        }
        let Some(panel) = self.selected_panel_mut() else {
            return vec![];
        };
        let jobs = panel.handle_key_event(key, Focus::Work);
        let toggle = panel.take_sidebar_toggle();
        let release = panel.take_focus_release();
        if release && self.in_launcher() {
            // A launcher has no module list to go back to.
            self.quit();
        } else if release {
            self.focus = Focus::Sidebar;
        }
        if toggle {
            self.toggle_sidebar();
        }
        jobs
    }
}

/// A key of the terminal as the password prompt takes it.
pub(super) fn prompt_key(code: KeyCode) -> prompt::Key {
    match code {
        KeyCode::Char(c) => prompt::Key::Char(c),
        KeyCode::Backspace => prompt::Key::Backspace,
        KeyCode::Enter => prompt::Key::Enter,
        KeyCode::Esc => prompt::Key::Escape,
        _ => prompt::Key::Other,
    }
}
