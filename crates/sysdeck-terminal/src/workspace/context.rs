//! What a tab or a split takes from the pane beside it: the folder to open in, and the name.

use std::path::PathBuf;

use super::Workspace;
use crate::pane::Pane;

impl Workspace {
    /// The folder of the program in the focused pane: what a new tab or split opens in.
    pub(super) fn focused_directory(&self) -> Option<PathBuf> {
        let id = self.tabs.get(self.active)?.focused;
        self.panes.get(&id)?.directory()
    }

    /// What each tab says of itself: what runs in its focused pane. Nothing is asked of the
    /// programs while there is a single tab, since the bar is not drawn then.
    pub(super) fn tab_titles(&self) -> Vec<Option<String>> {
        let several = self.tabs.len() > 1;
        self.tabs
            .iter()
            .map(|tab| {
                let pane = self.panes.get(&tab.focused).filter(|_| several);
                pane.and_then(Pane::title)
            })
            .collect()
    }
}
