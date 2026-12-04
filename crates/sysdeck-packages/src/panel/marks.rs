//! Marking several packages, across searches, to install or remove them together. A mark is kept
//! while one searches for other things; what a change installs or removes loses it.

use rust_i18n::t;
use sysdeck_packagekit::{Change, Package, PackageId};

use super::{PackagesPanel, installed};
use crate::act::Act;

/// Most packages marked: what one request of PackageKit takes.
pub const MOST_MARKED: usize = 500;

impl PackagesPanel {
    /// What the list shows: the packages of the query, those of one repository, or the marked
    /// ones.
    pub(crate) fn visible(&self) -> &[Package] {
        if self.only_marked {
            &self.marked
        } else if self.origin.is_some() {
            &self.shown
        } else {
            &self.packages
        }
    }

    pub(crate) fn is_marked(&self, id: &PackageId) -> bool {
        self.marked.iter().any(|p| p.id == *id)
    }

    /// Marks or unmarks the package under the cursor, and goes to the next.
    pub(super) fn toggle_mark(&mut self) {
        let Some(package) = self.visible().get(self.selected).cloned() else {
            return;
        };
        if self.is_marked(&package.id) {
            self.marked.retain(|p| p.id != package.id);
            self.unmarked();
        } else if self.marked.len() < MOST_MARKED {
            self.marked.push(package);
            self.step(1);
        } else {
            let text = t!("too_many_marked", count = MOST_MARKED).into_owned();
            self.notice = Some((text, false));
        }
    }

    /// The cursor stays inside what is shown, and a view of nothing marked closes.
    fn unmarked(&mut self) {
        if self.only_marked && self.marked.is_empty() {
            self.only_marked = false;
            self.selected = 0;
        }
        self.step(0);
    }

    pub(super) fn clear_marks(&mut self) {
        self.marked.clear();
        self.unmarked();
    }

    pub(super) fn toggle_only_marked(&mut self) {
        if self.only_marked || !self.marked.is_empty() {
            self.only_marked = !self.only_marked;
            self.selected = 0;
        } else {
            self.notice = Some((t!("none_marked").into_owned(), false));
        }
    }

    /// The marked packages, or the one under the cursor when none is.
    fn chosen(&self) -> Vec<&Package> {
        if self.marked.is_empty() {
            self.visible().get(self.selected).into_iter().collect()
        } else {
            self.marked.iter().collect()
        }
    }

    /// Installs those of the chosen that are not installed, or removes those that are.
    pub(super) fn ask_for_chosen(&mut self, remove: bool) {
        let ids: Vec<PackageId> = self
            .chosen()
            .into_iter()
            .filter(|p| installed(p) == remove)
            .map(|p| p.id.clone())
            .collect();
        if ids.is_empty() {
            let why = if remove {
                t!("not_installed")
            } else {
                t!("already_installed")
            };
            self.notice = Some((why.into_owned(), false));
            return;
        }
        let change = if remove {
            Change::Remove(ids)
        } else {
            Change::Install(ids)
        };
        self.start(Act::Packages(change));
    }

    /// What was installed or removed is no longer marked.
    pub(super) fn forget_marks(&mut self, change: &Change) {
        self.marked.retain(|p| !change.ids().contains(&p.id));
        self.unmarked();
    }
}
