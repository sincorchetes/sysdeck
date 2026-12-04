//! Where only the whole system can be updated (pacman), there is nothing to choose: `u` and `d`
//! take every update, except those held back, and nothing is marked.

use rust_i18n::t;
use sysdeck_packagekit::{Daemon, Info, Package, PackageId, UPGRADE_COMMAND, is_optimized};

use crossterm::event::KeyCode;

use super::{Stage, UpdatesPanel};

impl UpdatesPanel {
    pub(crate) fn whole(&self) -> bool {
        self.daemon
            .as_ref()
            .is_some_and(Daemon::whole_upgrades_only)
    }

    /// What `u` and `d` would update.
    pub(super) fn chosen(&self) -> Vec<PackageId> {
        if !self.whole() {
            return self.targets();
        }
        self.updates
            .iter()
            .filter(|u| u.package.info != Info::Blocked)
            .map(|u| u.id().clone())
            .collect()
    }

    pub(super) fn refuse_marking(&mut self) {
        self.notice = Some((t!("whole_only").into_owned(), false));
    }

    /// Whether the upgrade is left to the user, because PackageKit cannot install part of it.
    pub(super) fn leave_to_the_user(&mut self, ids: &[PackageId], plan: &[Package]) -> bool {
        let optimized = ids.iter().chain(plan.iter().map(|p| &p.id));
        let left = self.whole() && { optimized }.any(is_optimized);
        if left {
            self.stage = Stage::ByHand;
        }
        left
    }

    pub(super) fn answer_by_hand(&mut self, code: KeyCode) {
        self.stage = Stage::Idle;
        if matches!(code, KeyCode::Char('y' | 'Y')) {
            self.command = Some(UPGRADE_COMMAND.to_owned());
        }
    }
}
