//! What a tab or a split takes from the pane beside it: the folder to open in, and the name; and
//! the two ways to open a tab that are not a plain shell: one that has a command written in it,
//! and one for a program that is already running.

use std::path::PathBuf;

use sysdeck_panel::Job;

use super::{MAX_PANES, MAX_TABS, Tab, Workspace};
use crate::{layout::Node, pane::Pane, session::Spawned};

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

    /// A tab with `command` left to be typed once its shell is ready: never typed into a program
    /// that is running, and nothing that could run it (a line break or any other control
    /// character) is written. `None` when there is no room or the command is not text.
    pub fn type_in_new_tab(&mut self, command: &str) -> Option<Vec<Job>> {
        if command.chars().any(char::is_control) {
            return None;
        }
        let tabs = self.tab_count();
        let mut jobs = self.new_tab();
        if self.tab_count() == tabs {
            return None;
        }
        jobs.push(self.type_when_ready(command.as_bytes())?);
        Some(jobs)
    }

    /// Whether one more tab fits.
    pub fn has_room_for_a_tab(&self) -> bool {
        self.tabs.len() < MAX_TABS && self.panes.len() < MAX_PANES
    }

    /// A tab for a program that is already running, such as the console of a machine. Ask
    /// `has_room_for_a_tab` first: with no room the program is dropped, which ends it.
    pub fn new_tab_attached(&mut self, spawned: Spawned) -> Vec<Job> {
        if !self.has_room_for_a_tab() {
            return vec![];
        }
        let id = self.add_pane();
        self.tabs.push(Tab {
            root: Node::Leaf(id),
            focused: id,
        });
        self.active = self.tabs.len() - 1;
        self.panes
            .get_mut(&id)
            .map(|pane| pane.attach(spawned, id))
            .unwrap_or_default()
    }
}
