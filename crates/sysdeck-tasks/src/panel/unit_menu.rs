//! The menu of actions on a unit of the cgroup tree.

use crossterm::event::KeyCode;
use sysdeck_panel::Job;

use super::TasksPanel;
use crate::{
    menu::Key,
    unit_action::{UnitMenu, UnitTarget},
};

impl TasksPanel {
    /// Whether a menu has the keyboard: the signals, the nicenesses or the unit actions.
    pub(super) fn menu_open(&self) -> bool {
        self.processes.menu_open() || self.cgroups.menu.is_some()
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
                Some(menu) => vec![self.unit_controller.job(menu.target, action)],
                None => vec![],
            },
        }
    }
}
