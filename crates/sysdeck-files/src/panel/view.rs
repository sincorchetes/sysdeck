//! What of the folder is shown: the entries that pass the filter, and the cursor among them.

use super::FilesPanel;
use crate::model::Entry;

impl FilesPanel {
    /// The entries to show: hidden ones only when asked for, and those whose name has what
    /// was typed in the filter (case does not matter).
    pub(crate) fn visible(&self) -> Vec<&Entry> {
        let needle = self.filter.to_lowercase();
        self.listing().map_or_else(Vec::new, |listing| {
            listing
                .entries
                .iter()
                .filter(|e| self.show_hidden || !e.hidden())
                .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
                .collect()
        })
    }

    /// Where the cursor is among the visible entries: the selected one, or the first.
    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_deref();
        self.visible()
            .iter()
            .position(|e| Some(e.name.as_str()) == chosen)
            .unwrap_or(0)
    }

    /// The entry under the cursor.
    pub(crate) fn current(&self) -> Option<&Entry> {
        self.visible().get(self.cursor()).copied()
    }

    /// Moves the cursor `delta` entries, stopping at both ends.
    pub(super) fn step(&mut self, delta: isize) {
        let names: Vec<String> = self.visible().iter().map(|e| e.name.clone()).collect();
        if names.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(names.len() - 1);
        self.select(names[to].clone());
    }

    /// Puts the cursor on the first or the last entry.
    pub(super) fn jump(&mut self, last: bool) {
        let names: Vec<String> = self.visible().iter().map(|e| e.name.clone()).collect();
        let at = if last {
            names.len().saturating_sub(1)
        } else {
            0
        };
        if let Some(name) = names.get(at) {
            self.select(name.clone());
        }
    }

    /// The cursor is on `name`, and what is previewed follows it.
    pub(super) fn select(&mut self, name: String) {
        self.selected = Some(name);
        self.preview_current();
    }

    /// The folder above as the left column shows it: how many entries are scrolled out of
    /// sight, and the entries that are not hidden. The one this folder is in is kept in view.
    pub(crate) fn above_view(&self, rows: usize) -> (usize, Vec<&Entry>) {
        let Some(listing) = &self.above else {
            return (0, vec![]);
        };
        let shown: Vec<&Entry> = listing
            .entries
            .iter()
            .filter(|e| self.show_hidden || !e.hidden())
            .collect();
        let name = self.folder.file_name().map(|n| n.to_string_lossy());
        let here = shown
            .iter()
            .position(|e| Some(e.name.as_str()) == name.as_deref())
            .unwrap_or(0);
        (here.saturating_sub(rows / 2), shown)
    }
}
