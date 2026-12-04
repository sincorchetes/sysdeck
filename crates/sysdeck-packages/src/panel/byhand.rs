//! A change PackageKit cannot make (optimized builds, with pacman): its command is shown, and a
//! `y` writes it in the terminal for the user to run.

use rust_i18n::t;
use sysdeck_packagekit::{Change, Package, install_command, is_optimized};

use super::{PackagesPanel, Stage};
use crate::act::Act;

impl PackagesPanel {
    /// Whether this plan is left to the user, and, if it is, asks about it.
    pub(super) fn leave_to_the_user(&mut self, act: &Act, plan: &[Package]) -> bool {
        let Act::Packages(change @ (Change::Install(ids) | Change::Replace(ids))) = act else {
            return false;
        };
        let optimized = change.ids().iter().chain(plan.iter().map(|p| &p.id));
        if !self.whole() || !{ optimized }.any(is_optimized) {
            return false;
        }
        match install_command(ids) {
            Some(command) => self.stage = Stage::ByHand(command),
            None => {
                self.stage = Stage::Idle;
                self.notice = Some((t!("by_hand_unsafe").into_owned(), false));
            }
        }
        true
    }
}
