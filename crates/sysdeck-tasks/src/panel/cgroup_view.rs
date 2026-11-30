//! The keys that reach the cgroup tree, and how its reading starts.

use crossterm::event::KeyCode;
use sysdeck_panel::{Job, Load};

use super::{TasksPanel, View};
use crate::job;

impl TasksPanel {
    /// Shows `view` from its top. The first time the tree is shown, its reading starts:
    /// it needs more of systemd than the services do, so nobody pays for it before.
    pub(super) fn show(&mut self, view: View) -> Vec<Job> {
        self.view = view;
        self.reset_position();
        if view != View::Cgroups || self.cgroups.list != Load::Idle {
            return vec![];
        }
        self.cgroups.list = Load::Loading;
        vec![job::cgroup_job()]
    }

    /// `c` shows the tree, or goes back to the services if it already is shown.
    pub(super) fn toggle_cgroups(&mut self) -> Vec<Job> {
        let to = match self.view {
            View::Cgroups => View::Services,
            _ => View::Cgroups,
        };
        self.show(to)
    }

    /// A key in the tree while neither the filter nor a menu has the keyboard: Enter or
    /// the space bar folds and unfolds, the scrolling keys move the highlight.
    pub(super) fn cgroup_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter | KeyCode::Char(' ') => self.cgroups.toggle_fold(),
            other => {
                self.cgroups.navigate(other);
            }
        }
    }
}
