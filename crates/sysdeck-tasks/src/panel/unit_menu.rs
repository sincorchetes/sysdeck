//! The menu of actions on a unit of the cgroup tree.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::limit::Limits;
use sysdeck_panel::Job;

use super::TasksPanel;
use crate::{
    limit_prompt::{LimitKey, LimitPrompt},
    menu::Key,
    unit_action::{Change, UnitMenu, UnitTarget},
};

impl TasksPanel {
    /// Whether a menu or the prompt for a limit has the keyboard.
    pub(super) fn menu_open(&self) -> bool {
        self.processes.menu_open() || self.cgroups.menu.is_some() || self.cgroups.limit.is_some()
    }

    /// The help line while a menu or the prompt for a limit is open.
    pub(super) fn menu_help(&self) -> std::borrow::Cow<'static, str> {
        if self.cgroups.limit.is_some() {
            t!("help_limit")
        } else {
            t!("help_signal")
        }
    }

    /// Opens the prompt for a limit on `unit`, the one on the highlighted row. Nothing
    /// opens for a row that is a process.
    pub(super) fn open_limit_prompt(&mut self, unit: Option<(UnitTarget, Limits)>) {
        self.cgroups.limit = unit.map(|(target, current)| LimitPrompt::new(target, current));
    }

    /// A key while the prompt for a limit is open: it types, closes, or asks systemd to
    /// set the limit. Asking is a job, as for an action.
    pub(super) fn limit_key(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(prompt) = &mut self.cgroups.limit else {
            return vec![];
        };
        match prompt.handle_key(code) {
            LimitKey::Nothing => vec![],
            LimitKey::Close => {
                self.cgroups.limit = None;
                vec![]
            }
            LimitKey::Apply(limit) => match self.cgroups.limit.take() {
                Some(prompt) => vec![
                    self.unit_controller
                        .job(prompt.target, Change::Limit(limit)),
                ],
                None => vec![],
            },
        }
    }

    /// Opens the menu for `target`, the unit on the highlighted row. Nothing opens for a
    /// row that is a process.
    pub(super) fn open_unit_menu(&mut self, target: Option<UnitTarget>) {
        self.cgroups.menu = target.map(UnitMenu::new);
    }

    /// A key while the menu of unit actions is open: it moves, closes, or asks systemd.
    /// Asking is a job: systemd may wait for the password, and tells the panel later.
    pub(super) fn unit_menu_key(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(menu) = &mut self.cgroups.menu else {
            return vec![];
        };
        match menu.handle_key(code) {
            Key::Nothing => vec![],
            Key::Close => {
                self.cgroups.menu = None;
                vec![]
            }
            Key::Send(action) => match self.cgroups.menu.take() {
                Some(menu) => vec![
                    self.unit_controller
                        .job(menu.target, Change::Action(action)),
                ],
                None => vec![],
            },
        }
    }
}
