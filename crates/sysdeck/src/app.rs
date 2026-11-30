//! The shell: which panel is selected, where the focus is, and the keys that belong to
//! the shell itself. Everything else is the selected panel's business.

use crossterm::event::KeyCode;
use sysdeck_auth::Ask;
use sysdeck_panel::{Focus, Job, PanelView, Update};

use crate::{prompt::Prompt, registry};

pub struct App {
    panels: Vec<Box<dyn PanelView>>,
    selected: usize,
    focus: Focus,
    /// Panels that were already selected once, so `on_open` runs only the first time.
    opened: Vec<bool>,
    /// The password prompt of the polkit agent, over everything while it is on screen.
    prompt: Prompt,
    pub should_quit: bool,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// An app with the panels this build was compiled with.
    pub fn new() -> Self {
        Self::with_panels(registry::panels())
    }

    pub fn with_panels(panels: Vec<Box<dyn PanelView>>) -> Self {
        Self {
            opened: vec![false; panels.len()],
            prompt: Prompt::default(),
            panels,
            selected: 0,
            focus: Focus::Sidebar,
            should_quit: false,
        }
    }

    /// The work to start when the program starts: every panel's start-up jobs, and the
    /// first visit of the panel that is selected from the beginning.
    pub fn start(&mut self) -> Vec<Job> {
        let mut jobs: Vec<Job> = self.panels.iter_mut().flat_map(|p| p.on_start()).collect();
        jobs.extend(self.open_selected());
        jobs
    }

    pub fn panels(&self) -> &[Box<dyn PanelView>] {
        &self.panels
    }

    /// Index of the selected panel in [`App::panels`].
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn selected_panel_mut(&mut self) -> Option<&mut Box<dyn PanelView>> {
        self.panels.get_mut(self.selected)
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn next(&mut self) {
        if !self.panels.is_empty() {
            self.selected = (self.selected + 1) % self.panels.len();
        }
    }

    pub fn prev(&mut self) {
        if !self.panels.is_empty() {
            self.selected = (self.selected + self.panels.len() - 1) % self.panels.len();
        }
    }

    pub fn quit(&mut self) {
        self.should_quit = true;
    }

    /// Hands a job message to the panel it is addressed to. Messages for a panel that is
    /// not in this build are dropped.
    pub fn apply(&mut self, update: Update) {
        if let Some(panel) = self.panels.iter_mut().find(|p| p.id() == update.panel) {
            panel.apply(update.message);
        }
    }

    pub fn prompt(&self) -> &Prompt {
        &self.prompt
    }

    /// Takes what the polkit agent needs from the user.
    pub fn apply_ask(&mut self, ask: Ask) {
        self.prompt.apply(ask);
    }

    /// Applies a key press. While the password prompt is on screen it takes every key.
    /// Otherwise the shell takes quitting, moving between the sidebar and the
    /// work area, and choosing a panel; any other key goes to the selected panel. A
    /// panel that is taking typed text gets every key while it has the focus.
    /// Returns the work to start.
    pub fn handle_key(&mut self, code: KeyCode) -> Vec<Job> {
        if self.prompt.handle_key(code) {
            return vec![];
        }
        if self.focus == Focus::Work
            && let Some(panel) = self.selected_panel_mut().filter(|p| p.captures_text())
        {
            return panel.handle_key(code, Focus::Work);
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
            (Focus::Sidebar, KeyCode::Enter | KeyCode::Right | KeyCode::Char('l')) => {
                if !self.panels.is_empty() {
                    self.focus = Focus::Work;
                }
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

    /// Runs the selected panel's `on_open` if this is its first visit.
    fn open_selected(&mut self) -> Vec<Job> {
        match self.opened.get_mut(self.selected) {
            Some(opened) if !*opened => {
                *opened = true;
                self.panels[self.selected].on_open()
            }
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests;
