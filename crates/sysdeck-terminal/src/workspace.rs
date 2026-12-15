//! Tabs, each with a tree of panes, and the programs that run in them.

use std::collections::HashMap;

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{Block, Borders},
};
use sysdeck_panel::{Job, palette};

use crate::{
    clicks::Clicks,
    layout::{Direction, Node, PaneId, Path},
    pane::Pane,
    pump::{self, Event},
    session::Spawner,
    tab_bar,
};

mod context;
mod placement;
mod report;
mod resize;

pub use placement::Heading;

/// Most tabs and most panes in all, so that opening them cannot use memory without
/// bound: each pane holds its own screen and scrollback.
pub const MAX_TABS: usize = 8;
pub const MAX_PANES: usize = 16;

struct Tab {
    root: Node,
    focused: PaneId,
}

pub struct Workspace {
    spawner: Box<dyn Spawner>,
    /// Lines of history each pane keeps.
    scrollback: usize,
    tabs: Vec<Tab>,
    active: usize,
    panes: HashMap<PaneId, Pane>,
    /// Ids are never reused, so a message for a closed pane is never taken for a new one.
    next_id: PaneId,
    /// Where each pane of the active tab was drawn last, borders included, to find the
    /// one under the mouse.
    placed: Vec<(PaneId, Rect)>,
    /// The pane where the mouse button went down and has not come up: it is the one that
    /// keeps selecting, wherever the pointer goes.
    dragging: Option<PaneId>,
    /// The pane whose program was told that a button went down and not yet that it came up.
    reporting: Option<PaneId>,
    /// The area the panes of the active tab were last laid out in, and the divider being
    /// dragged in it.
    area: Rect,
    resizing: Option<Path>,
    clicks: Clicks,
    bar: Rect,
}

impl Workspace {
    pub fn new(spawner: Box<dyn Spawner>, scrollback: usize) -> Self {
        Self {
            spawner,
            scrollback,
            tabs: Vec::new(),
            active: 0,
            panes: HashMap::new(),
            next_id: 1,
            placed: Vec::new(),
            dragging: None,
            reporting: None,
            area: Rect::default(),
            resizing: None,
            clicks: Clicks::default(),
            bar: Rect::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        !self.tabs.is_empty()
    }

    /// Starts the first tab; later calls do nothing.
    pub fn open(&mut self) -> Vec<Job> {
        if self.is_open() {
            vec![]
        } else {
            self.new_tab()
        }
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    #[cfg(test)]
    pub fn pane_count(&self) -> usize {
        self.panes.len()
    }

    #[cfg(test)]
    pub fn active_tab(&self) -> usize {
        self.active
    }

    #[cfg(test)]
    pub fn focused_id(&self) -> Option<PaneId> {
        self.tabs.get(self.active).map(|tab| tab.focused)
    }

    pub fn focused_pane(&mut self) -> Option<&mut Pane> {
        let id = self.tabs.get(self.active)?.focused;
        self.panes.get_mut(&id)
    }

    pub fn focused_is_live(&mut self) -> bool {
        self.focused_pane().is_some_and(|pane| pane.is_live())
    }

    pub fn new_tab(&mut self) -> Vec<Job> {
        if self.tabs.len() >= MAX_TABS || self.panes.len() >= MAX_PANES {
            return vec![];
        }
        let directory = self.focused_directory();
        let id = self.add_pane();
        self.tabs.push(Tab {
            root: Node::Leaf(id),
            focused: id,
        });
        self.active = self.tabs.len() - 1;
        self.start(id, directory.as_deref())
    }

    /// Splits the focused pane; the new one gets the focus.
    pub fn split(&mut self, direction: Direction) -> Vec<Job> {
        if self.panes.len() >= MAX_PANES || !self.is_open() {
            return vec![];
        }
        let directory = self.focused_directory();
        let id = self.add_pane();
        let tab = &mut self.tabs[self.active];
        if !tab.root.split(tab.focused, id, direction) {
            self.panes.remove(&id);
            return vec![];
        }
        tab.focused = id;
        self.start(id, directory.as_deref())
    }

    /// Closes the focused pane (its program ends). The last pane of the last tab stays:
    /// there is always something to show.
    pub fn close_focused(&mut self) {
        if let Some(id) = self.tabs.get(self.active).map(|tab| tab.focused) {
            self.close(id);
        }
    }

    /// Closes a pane of any tab, and its tab if it was the only one in it. The sibling
    /// takes the space, and the focus if the pane had it.
    fn close(&mut self, closing: PaneId) {
        let only_tab = self.tabs.len() == 1;
        let Some(at) = self
            .tabs
            .iter()
            .position(|tab| tab.root.leaves().contains(&closing))
        else {
            return;
        };
        let tab = &mut self.tabs[at];
        let root = std::mem::replace(&mut tab.root, Node::Leaf(closing));
        match root.without(closing) {
            Some(rest) => {
                if tab.focused == closing {
                    tab.focused = rest.leaves()[0];
                }
                tab.root = rest;
            }
            None if !only_tab => {
                self.tabs.remove(at);
                if at < self.active {
                    self.active -= 1;
                }
                self.active = self.active.min(self.tabs.len() - 1);
            }
            None => return,
        }
        self.panes.remove(&closing);
    }

    pub fn next_pane(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let leaves = tab.root.leaves();
        let at = leaves.iter().position(|id| *id == tab.focused).unwrap_or(0);
        tab.focused = leaves[(at + 1) % leaves.len()];
    }

    pub fn next_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + 1) % self.tabs.len();
        }
    }

    pub fn prev_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
        }
    }

    /// Starts the program again in the focused pane if it is not running.
    pub fn restart_focused(&mut self) -> Vec<Job> {
        let Some(id) = self.tabs.get(self.active).map(|tab| tab.focused) else {
            return vec![];
        };
        if self.focused_is_live() {
            vec![]
        } else {
            self.start(id, None)
        }
    }

    /// Leaves text to be typed in the focused pane once its program is ready; the job that
    /// comes back is what tells when. `None` if nothing runs there.
    pub fn type_when_ready(&mut self, bytes: &[u8]) -> Option<Job> {
        let id = self.tabs.get(self.active)?.focused;
        let generation = self.panes.get_mut(&id)?.type_when_ready(bytes)?;
        Some(pump::ticks(id, generation))
    }

    /// Output or the end of a program. A pane whose program ended closes by itself; the
    /// only one left stays to say so, and `true` tells the caller that nothing else is
    /// left to show.
    pub fn apply(&mut self, event: Event) -> bool {
        let Some(pane) = self.panes.get_mut(&event.pane) else {
            return false;
        };
        if !pane.apply(event.generation, event.kind) {
            return false;
        }
        if self.panes.len() > 1 {
            self.close(event.pane);
            return false;
        }
        true
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect) {
        if !self.is_open() {
            return;
        }
        self.bar = area;
        let area = tab_bar::draw(frame, area, &self.tab_titles(), self.active);
        self.area = area;
        let tab = &self.tabs[self.active];
        let (focused, rects) = (tab.focused, tab.root.rects(area));
        self.placed.clone_from(&rects);
        if let [(id, rect)] = rects[..] {
            self.draw_pane(frame, id, rect);
            return;
        }
        for (id, rect) in rects {
            let color = if id == focused {
                palette::accent()
            } else {
                palette::muted()
            };
            let block = Block::new()
                .borders(Borders::ALL)
                .border_style(Style::new().fg(color));
            let inner = block.inner(rect);
            frame.render_widget(block, rect);
            self.draw_pane(frame, id, inner);
        }
    }

    fn draw_pane(&mut self, frame: &mut Frame, id: PaneId, area: Rect) {
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.draw(frame, area);
        }
    }

    fn add_pane(&mut self) -> PaneId {
        let id = self.next_id;
        self.next_id += 1;
        self.panes.insert(id, Pane::new(self.scrollback));
        id
    }

    fn start(&mut self, id: PaneId, directory: Option<&std::path::Path>) -> Vec<Job> {
        match self.panes.get_mut(&id) {
            Some(pane) => pane.start(self.spawner.as_ref(), id, directory),
            None => vec![],
        }
    }
}
