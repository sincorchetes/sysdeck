//! The keys that reach the list of services: moving the highlight and acting on the unit
//! under it, with the same menu of actions and prompt for limits as the tree.

use crossterm::event::KeyCode;
use sysdeck_core::usage::UnitUsage;
use sysdeck_panel::{Load, PAGE};

use super::TasksPanel;
use crate::unit_action::UnitTarget;

impl TasksPanel {
    fn services(&self) -> &[UnitUsage] {
        match &self.usage {
            Load::Ready(units) => units,
            _ => &[],
        }
    }

    /// The highlighted row, kept inside the list.
    pub(crate) fn selected_service_index(&self) -> usize {
        self.services_selected
            .min(self.services().len().saturating_sub(1))
    }

    /// The highlighted service, if there are any.
    pub(crate) fn selected_service(&self) -> Option<&UnitUsage> {
        self.services().get(self.selected_service_index())
    }

    /// A key in the list of services while no menu has the keyboard. `U` opens the menu
    /// of actions on the unit and `L` the prompt for a limit, as in the tree; the
    /// scrolling keys move the highlight.
    pub(super) fn services_key(&mut self, code: KeyCode) {
        self.cgroups.outcome = None;
        match code {
            KeyCode::Char('U') => {
                let target = self.selected_service().map(UnitTarget::of);
                self.open_unit_menu(target);
            }
            KeyCode::Char('L') => {
                let unit = self
                    .selected_service()
                    .map(|unit| (UnitTarget::of(unit), unit.limits));
                self.open_limit_prompt(unit);
            }
            other => self.move_service(other),
        }
    }

    fn move_service(&mut self, code: KeyCode) {
        let rows = self.services().len();
        let at = self.selected_service_index();
        let to = match code {
            KeyCode::Down | KeyCode::Char('j') => at + 1,
            KeyCode::Up | KeyCode::Char('k') => at.saturating_sub(1),
            KeyCode::PageDown => at + PAGE,
            KeyCode::PageUp => at.saturating_sub(PAGE),
            _ => return,
        };
        self.services_selected = to.min(rows.saturating_sub(1));
    }
}
