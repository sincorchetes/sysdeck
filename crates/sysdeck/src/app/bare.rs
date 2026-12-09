//! The module list, and hiding it to leave only the terminal.

use sysdeck_panel::{Focus, Job};

use super::App;

const TERMINAL: &str = "terminal";

#[derive(Default)]
pub(super) struct Bare {
    hidden: bool,
    /// Started as a terminal: it closes when its last program ends, as terminals do.
    quits_with_program: bool,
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
        };
    }

    /// Whether only the panel is drawn: the list was hidden and the terminal is in use.
    pub fn is_bare(&self) -> bool {
        self.bare.hidden
            && self.focus == Focus::Work
            && self
                .panels
                .get(self.selected)
                .is_some_and(|p| p.id() == TERMINAL)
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
