use crossterm::event::KeyCode;
use sysdeck_core::{firewall::FirewallStatus, netfilter::Rule};

use crate::{
    panel::Panel,
    rules_view::{self, Tab},
};

/// State of data that is fetched asynchronously over D-Bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Load<T, E = String> {
    /// Not requested yet (loaded on demand).
    Idle,
    Loading,
    Ready(T),
    Failed(E),
}

/// Why the rules could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesFailure {
    /// The service refused: the user is not allowed to read the rules.
    Denied,
    /// `sysdeckd` is not installed or cannot be started.
    Unavailable,
    Other(String),
}

/// Results sent to the UI loop by background D-Bus tasks.
#[derive(Debug)]
pub enum Msg {
    Firewall(Result<FirewallStatus, String>),
    Rules(Result<Vec<Rule>, RulesFailure>),
}

/// Work the UI loop must start in response to a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    LoadRules,
}

/// Which part of the screen receives the navigation keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Work,
}

const PAGE: usize = 10;

#[derive(Debug)]
pub struct App {
    selected: usize,
    focus: Focus,
    scroll: usize,
    /// The tab the user picked in the Firewall panel. Kept by name, not position, so
    /// it survives a reload of the rules (see [`App::active_tab`]).
    tab: Tab,
    pub should_quit: bool,
    pub firewall: Load<FirewallStatus>,
    pub rules: Load<Vec<Rule>, RulesFailure>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            selected: 0,
            focus: Focus::Sidebar,
            scroll: 0,
            tab: Tab::Status,
            should_quit: false,
            // The service status is loaded at startup; the rules only when asked for.
            firewall: Load::Loading,
            rules: Load::Idle,
        }
    }
}

impl App {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn selected(&self) -> Panel {
        Panel::ALL[self.selected]
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    /// The Firewall panel's tabs: Status, plus All and one per interface once the rules
    /// are loaded.
    pub fn tabs(&self) -> Vec<Tab> {
        match &self.rules {
            Load::Ready(rules) => rules_view::tabs(rules),
            _ => vec![Tab::Status],
        }
    }

    /// The tab being shown. While the rules reload their tabs vanish for a moment, and
    /// Status is shown meanwhile; the choice comes back with the rules.
    pub fn active_tab(&self) -> Tab {
        if self.tabs().contains(&self.tab) {
            self.tab.clone()
        } else {
            Tab::Status
        }
    }

    pub fn next(&mut self) {
        self.select((self.selected + 1) % Panel::ALL.len());
    }

    pub fn prev(&mut self) {
        self.select((self.selected + Panel::ALL.len() - 1) % Panel::ALL.len());
    }

    fn select(&mut self, index: usize) {
        self.selected = index;
        self.scroll = 0;
    }

    pub fn quit(&mut self) {
        self.should_quit = true;
    }

    /// Keeps the scroll offset inside the content; called by the renderer, which
    /// is the one that knows how tall the content and the viewport are.
    pub fn clamp_scroll(&mut self, max: usize) {
        self.scroll = self.scroll.min(max);
    }

    /// Applies a background task result to the application state.
    pub fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Firewall(Ok(status)) => self.firewall = Load::Ready(status),
            Msg::Firewall(Err(e)) => self.firewall = Load::Failed(e),
            Msg::Rules(Ok(rules)) => self.rules = Load::Ready(rules),
            Msg::Rules(Err(failure)) => self.rules = Load::Failed(failure),
        }
    }

    /// Applies a key press to the application state. Returns work to start, if any.
    pub fn handle_key(&mut self, code: KeyCode) -> Option<Command> {
        match (self.focus, code) {
            (_, KeyCode::Char('q')) | (Focus::Sidebar, KeyCode::Esc) => self.quit(),
            (_, KeyCode::Char('r')) if self.selected() == Panel::Firewall => {
                return self.request_rules();
            }
            (Focus::Sidebar, KeyCode::Down | KeyCode::Char('j')) => {
                self.next();
                return self.load_rules_on_first_visit();
            }
            (Focus::Sidebar, KeyCode::Up | KeyCode::Char('k')) => {
                self.prev();
                return self.load_rules_on_first_visit();
            }
            (Focus::Sidebar, KeyCode::Enter | KeyCode::Right | KeyCode::Char('l')) => {
                self.focus = Focus::Work;
            }
            (Focus::Work, KeyCode::Esc | KeyCode::Left | KeyCode::Char('h')) => {
                self.focus = Focus::Sidebar;
            }
            (Focus::Work, KeyCode::Down | KeyCode::Char('j')) => self.scroll += 1,
            (Focus::Work, KeyCode::Up | KeyCode::Char('k')) => {
                self.scroll = self.scroll.saturating_sub(1);
            }
            (Focus::Work, KeyCode::PageDown) => self.scroll += PAGE,
            (Focus::Work, KeyCode::PageUp) => self.scroll = self.scroll.saturating_sub(PAGE),
            (Focus::Work, KeyCode::Tab) if self.selected() == Panel::Firewall => self.step_tab(1),
            (Focus::Work, KeyCode::BackTab) if self.selected() == Panel::Firewall => {
                self.step_tab(-1);
            }
            (Focus::Work, KeyCode::Char(digit @ '1'..='9'))
                if self.selected() == Panel::Firewall =>
            {
                self.jump_tab(usize::from(digit as u8 - b'1'));
            }
            _ => {}
        }
        None
    }

    /// Moves to the next (`1`) or previous (`-1`) tab, wrapping around.
    fn step_tab(&mut self, delta: isize) {
        let tabs = self.tabs();
        let current = self.active_tab();
        let at = tabs.iter().position(|t| *t == current).unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(tabs.len() as isize) as usize;
        self.set_tab(tabs[next].clone());
    }

    /// Jumps to the n-th tab (counting from 0), if there is one.
    fn jump_tab(&mut self, index: usize) {
        if let Some(tab) = self.tabs().get(index).cloned() {
            self.set_tab(tab);
        }
    }

    fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.scroll = 0;
    }

    /// The rules are read when the Firewall panel is first shown, not at startup, so
    /// `sysdeckd` is only started (by D-Bus activation) when someone looks at them.
    fn load_rules_on_first_visit(&mut self) -> Option<Command> {
        if self.selected() == Panel::Firewall && self.rules == Load::Idle {
            return self.request_rules();
        }
        None
    }

    /// Asks for a (re)load, unless one is already running.
    fn request_rules(&mut self) -> Option<Command> {
        if self.rules == Load::Loading {
            return None;
        }
        self.rules = Load::Loading;
        Some(Command::LoadRules)
    }
}

#[cfg(test)]
mod tests;
