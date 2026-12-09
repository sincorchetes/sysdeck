//! The module list, and hiding it to leave only the terminal.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sysdeck_panel::{Focus, Job};

use super::App;

const TERMINAL: &str = "terminal";
const APPS: &str = "apps";

#[derive(Default)]
pub(super) struct Bare {
    hidden: bool,
    /// Started as a terminal: it closes when its last program ends, as terminals do.
    quits_with_program: bool,
    /// Started as a launcher: it closes once an application is started, or with `Esc`.
    launcher: bool,
    /// `Ctrl+B` was typed where the terminal is not the one reading the keys.
    leader: bool,
}

impl App {
    /// Starts as a terminal: its panel on the whole screen. Without that panel in this
    /// build, sysdeck starts as usual.
    pub fn start_as_terminal(&mut self) {
        let Some(at) = self.panels.iter().position(|p| p.id() == TERMINAL) else {
            return;
        };
        self.selected = at;
        self.focus = Focus::Work;
        self.bare = Bare {
            hidden: true,
            quits_with_program: true,
            launcher: false,
            leader: false,
        };
    }

    /// Starts as a launcher: the Apps panel on the whole screen, ready to filter. Without that
    /// panel in this build, sysdeck starts as usual.
    pub fn start_as_launcher(&mut self) -> Vec<Job> {
        let Some(at) = self.panels.iter().position(|p| p.id() == APPS) else {
            return vec![];
        };
        self.selected = at;
        self.focus = Focus::Work;
        self.bare = Bare {
            hidden: true,
            quits_with_program: true,
            launcher: true,
            leader: false,
        };
        let mut jobs = self.open_selected();
        // `/` opens the filter, so typing a name finds the application.
        jobs.extend(self.panels[at].handle_key(KeyCode::Char('/'), Focus::Work));
        jobs
    }

    /// Whether the launcher is what is on screen.
    pub(super) fn in_launcher(&self) -> bool {
        self.bare.launcher
            && self.focus == Focus::Work
            && self
                .panels
                .get(self.selected)
                .is_some_and(|p| p.id() == APPS)
    }

    /// The terminal's `Ctrl+B m` typed anywhere else, so the same keys that brought the list
    /// back hide it again: it goes to the terminal, alone. `None` for a key that is not part
    /// of it.
    pub(super) fn terminal_chord(&mut self, key: KeyEvent) -> Option<Vec<Job>> {
        let after_leader = std::mem::take(&mut self.bare.leader);
        if self.prompt.is_active() || self.help.is_open() || self.nix.is_open() {
            return None;
        }
        let terminal = self.panels.iter().position(|p| p.id() == TERMINAL)?;
        if key.code == KeyCode::Char('b') && key.modifiers == KeyModifiers::CONTROL {
            self.bare.leader = true;
            return Some(vec![]);
        }
        if !after_leader {
            return None;
        }
        if key.code != KeyCode::Char('m') {
            return Some(vec![]);
        }
        self.selected = terminal;
        self.focus = Focus::Work;
        self.bare.hidden = true;
        Some(self.open_selected())
    }

    /// Whether only the panel is drawn: the launcher, or the list was hidden and the terminal is
    /// in use.
    pub fn is_bare(&self) -> bool {
        self.in_launcher()
            || (self.bare.hidden
                && self.focus == Focus::Work
                && self
                    .panels
                    .get(self.selected)
                    .is_some_and(|p| p.id() == TERMINAL))
    }

    /// Hides the module list, or brings it back with the focus on it.
    pub(super) fn toggle_sidebar(&mut self) {
        self.bare.hidden = !self.bare.hidden;
        if !self.bare.hidden {
            self.focus = Focus::Sidebar;
        }
    }

    /// The panel on screen has nothing left to run and gives the focus back.
    pub(super) fn released(&mut self) {
        if self.bare.quits_with_program && self.is_bare() {
            self.quit();
        } else {
            self.focus = Focus::Sidebar;
        }
    }

    /// Writes the fold to the configuration file, on its own task. It is a preference: if the
    /// file cannot be written the module list is still folded, only not remembered.
    pub(super) fn remember_fold(&self) -> Vec<Job> {
        let Some(store) = self.store.clone() else {
            return vec![];
        };
        let folded = self.folded;
        vec![Job::new("shell", move |_| async move {
            let _ = tokio::task::spawn_blocking(move || store.update(|c| c.folded = folded)).await;
        })]
    }
}
