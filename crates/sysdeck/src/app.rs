//! The shell: which panel is selected, where the focus is, and the keys that belong to
//! the shell itself. Everything else is the selected panel's business.

use crossterm::event::{KeyCode, KeyEvent};
use sysdeck_auth::Ask;
use sysdeck_panel::{Focus, Job, PanelView, ShortcutGroup, Update};

use sysdeck_core::config::Store;

use crate::{
    calendar::Calendar,
    clock, help,
    help::HelpModal,
    hits::Hits,
    nix_modal::NixModal,
    prompt::{self, Prompt},
    registry,
    startup::Startup,
};

pub struct App {
    panels: Vec<Box<dyn PanelView>>,
    selected: usize,
    focus: Focus,
    /// Panels that were already selected once, so `on_open` runs only the first time.
    opened: Vec<bool>,
    /// The password prompt of the polkit agent, over everything while it is on screen.
    prompt: Prompt,
    /// The list of keys, opened with `?` over the screen.
    help: HelpModal,
    /// The NixOS configuration of the selected panel, opened with `#`.
    nix: NixModal,
    /// The calendar over the corner, opened from the clock.
    calendar: Calendar,
    /// Whether the module list shows only the icons, to leave more room for the work area.
    folded: bool,
    bare: bare::Bare,
    /// Where the last frame drew what can be clicked.
    hits: Hits,
    /// The configuration file, where the fold is remembered; none in tests.
    store: Option<Store>,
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
            help: HelpModal::default(),
            nix: NixModal::default(),
            calendar: Calendar::default(),
            panels,
            selected: 0,
            focus: Focus::Sidebar,
            folded: false,
            bare: Default::default(),
            hits: Hits::default(),
            store: None,
            should_quit: false,
        }
    }

    /// An app as the configuration file says: only the modules that are on, and the module
    /// list folded or not. The colors and icons are put by [`Startup::apply`].
    pub fn configured(startup: Startup) -> Self {
        let every = registry::panels_with(&startup.config);
        let all = every
            .iter()
            .map(|panel| (panel.id().to_owned(), panel.title().into_owned()))
            .collect();
        let mut panels: Vec<_> = every
            .into_iter()
            .filter(|panel| startup.config.is_enabled(panel.id()))
            .collect();
        registry::add_settings(&mut panels, all, &startup);
        let mut app = Self::with_panels(panels);
        app.folded = startup.config.folded;
        app.store = startup.store;
        app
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

    /// The panel on screen: the jobs of the others rest (`Visibility`).
    pub fn shown_panel(&self) -> Option<&'static str> {
        self.panels.get(self.selected).map(|panel| panel.id())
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

    pub fn is_folded(&self) -> bool {
        self.folded
    }

    /// Folds the module list to its icons, or unfolds it.
    pub fn toggle_fold(&mut self) {
        self.folded = !self.folded;
    }

    pub fn quit(&mut self) {
        self.should_quit = true;
    }

    /// Hands a job message to the panel it is addressed to. Messages for a panel that is
    /// not in this build are dropped.
    ///
    /// A panel may answer a message by asking to give the focus back (a terminal whose
    /// program ended). The request is always taken, so it cannot linger and fire on a
    /// later key; it only moves the focus when the panel is the one on screen.
    pub fn apply(&mut self, update: Update) {
        let on_screen = self.panels.get(self.selected).map(|p| p.id());
        let mut launched = false;
        if let Some(panel) = self.panels.iter_mut().find(|p| p.owns(update.panel)) {
            panel.apply_to(update.panel, update.message);
            launched = panel.take_launched();
            if panel.take_focus_release() && Some(panel.id()) == on_screen {
                self.released();
            }
        }
        // A launcher has done what it was opened for.
        if launched && self.in_launcher() {
            self.quit();
        }
    }

    pub fn prompt(&self) -> &Prompt {
        &self.prompt
    }

    /// Takes what the polkit agent needs from the user.
    pub fn apply_ask(&mut self, ask: Ask) {
        self.prompt.apply(ask);
    }

    /// The calendar, for the screen to draw.
    pub(crate) fn calendar(&self) -> &Calendar {
        &self.calendar
    }

    /// The help modal, for the screen to draw.
    pub fn help_modal_mut(&mut self) -> &mut HelpModal {
        &mut self.help
    }

    /// What the help modal lists: the title of the selected panel, its keys and the
    /// shell's.
    pub fn help_content(&self) -> (String, Vec<ShortcutGroup>) {
        let Some(panel) = self.panels.get(self.selected) else {
            return (String::new(), help::groups("", vec![]));
        };
        let title = panel.title().into_owned();
        let groups = help::groups(&title, panel.shortcuts());
        (title, groups)
    }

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

/// A key of the terminal as the password prompt takes it.
fn prompt_key(code: KeyCode) -> prompt::Key {
    match code {
        KeyCode::Char(c) => prompt::Key::Char(c),
        KeyCode::Backspace => prompt::Key::Backspace,
        KeyCode::Enter => prompt::Key::Enter,
        KeyCode::Esc => prompt::Key::Escape,
        _ => prompt::Key::Other,
    }
}

mod bare;
#[cfg(test)]
mod bare_tests;
#[cfg(test)]
mod calendar_tests;
#[cfg(test)]
mod click_tests;
mod handoff;
#[cfg(test)]
mod handoff_tests;
mod mouse;
mod nix;

#[cfg(test)]
mod help_tests;
#[cfg(test)]
mod key_event_tests;
#[cfg(test)]
mod mouse_tests;
#[cfg(test)]
mod nix_tests;
#[cfg(test)]
mod prompt_tests;
#[cfg(test)]
mod tests;
