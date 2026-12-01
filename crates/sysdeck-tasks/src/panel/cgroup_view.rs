//! The keys that reach the cgroup tree, and how its reading starts.

use crossterm::event::KeyCode;
use sysdeck_panel::{Job, Load};

use super::{TasksPanel, View};
use crate::{cgroups::listed, job, scope::Command, signals::Target, unit_action::UnitTarget};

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

    /// A key in the tree while neither the filter nor a menu has the keyboard. On a
    /// cgroup, Enter or the space bar folds and unfolds it; on a process, Enter opens its
    /// detail, `K` the menu of signals and `N` the menu of nicenesses, as in the process
    /// view. `p` shows or hides the processes, `a` and `o` choose whose are read, and the
    /// scrolling keys move the highlight.
    pub(super) fn cgroup_key(&mut self, code: KeyCode) {
        self.processes.forget_outcomes();
        self.cgroups.outcome = None;
        let processes = listed(&self.processes.list);
        let chosen = self.cgroups.selected_process(processes).cloned();
        match code {
            KeyCode::Enter => match chosen {
                Some(usage) => {
                    self.processes.open_detail_of(&usage);
                    self.scroll.reset();
                }
                None => self.cgroups.toggle_fold(processes),
            },
            KeyCode::Char(' ') => self.cgroups.toggle_fold(processes),
            KeyCode::Char('K') => {
                self.processes
                    .open_menu_for(chosen.as_ref().map(Target::of));
            }
            KeyCode::Char('N') => {
                self.processes
                    .open_nice_menu_for(chosen.as_ref().map(Target::of));
            }
            KeyCode::Char('U') => {
                let unit = self.cgroups.selected_unit(processes);
                let target = unit.map(UnitTarget::of);
                self.open_unit_menu(target);
            }
            KeyCode::Char('L') => {
                let unit = self.cgroups.selected_unit(processes);
                let unit = unit.map(|unit| (UnitTarget::of(unit), unit.limits));
                self.open_limit_prompt(unit);
            }
            KeyCode::Char('p') => self.cgroups.toggle_processes(),
            KeyCode::Char('i') => self.cgroups.toggle_active_only(),
            KeyCode::Char('a') => self.command(Command::ShowAll),
            KeyCode::Char('o') => self.command(Command::ShowOwn),
            other => {
                self.cgroups.navigate(other, processes);
            }
        }
    }
}
