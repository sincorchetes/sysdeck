//! Where only the whole system can be updated (pacman), there is nothing to choose: `u` and `d`
//! take every update, except those held back, and nothing is marked.

use rust_i18n::t;
use sysdeck_packagekit::{Daemon, Info, PackageId};

use super::UpdatesPanel;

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
}
