//! Tabs, each with a tree of panes, and the programs that run in them.

use std::collections::HashMap;

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders},
};
use sysdeck_panel::{Job, palette};

use crate::{
    layout::{Direction, Node, PaneId},
    pane::Pane,
    pump::Event,
    session::Spawner,
};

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
    tabs: Vec<Tab>,
    active: usize,
    panes: HashMap<PaneId, Pane>,
    /// Ids are never reused, so a message for a closed pane is never taken for a new one.
    next_id: PaneId,
}

impl Workspace {
    pub fn new(spawner: Box<dyn Spawner>) -> Self {
        Self {
            spawner,
            tabs: Vec::new(),
            active: 0,
            panes: HashMap::new(),
            next_id: 1,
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

    #[cfg(test)]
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
        let id = self.add_pane();
        self.tabs.push(Tab {
            root: Node::Leaf(id),
            focused: id,
        });
        self.active = self.tabs.len() - 1;
        self.start(id)
    }

    /// Splits the focused pane; the new one gets the focus.
    pub fn split(&mut self, direction: Direction) -> Vec<Job> {
        if self.panes.len() >= MAX_PANES || !self.is_open() {
            return vec![];
        }
        let id = self.add_pane();
        let tab = &mut self.tabs[self.active];
        if !tab.root.split(tab.focused, id, direction) {
            self.panes.remove(&id);
            return vec![];
        }
        tab.focused = id;
        self.start(id)
    }

    /// Closes the focused pane (its program ends). The last pane of the last tab stays:
    /// there is always something to show.
    pub fn close_focused(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let closing = tab.focused;
        let root = std::mem::replace(&mut tab.root, Node::Leaf(closing));
        match root.without(closing) {
            Some(rest) => {
                tab.focused = rest.leaves()[0];
                tab.root = rest;
            }
            None if self.tabs.len() > 1 => {
                self.tabs.remove(self.active);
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
            self.start(id)
        }
    }

    pub fn apply(&mut self, event: Event) {
        if let Some(pane) = self.panes.get_mut(&event.pane) {
            pane.apply(event.generation, event.kind);
        }
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect) {
        if !self.is_open() {
            return;
        }
        let area = self.draw_tab_bar(frame, area);
        let tab = &self.tabs[self.active];
        let (focused, rects) = (tab.focused, tab.root.rects(area));
        if let [(id, rect)] = rects[..] {
            self.draw_pane(frame, id, rect);
            return;
        }
        for (id, rect) in rects {
            let color = if id == focused {
                palette::ACCENT
            } else {
                palette::MUTED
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

    /// With more than one tab, the first row names them; returns what is left below.
    fn draw_tab_bar(&self, frame: &mut Frame, area: Rect) -> Rect {
        if self.tabs.len() < 2 || area.height < 2 {
            return area;
        }
        let spans: Vec<Span> = (0..self.tabs.len())
            .map(|i| {
                let style = if i == self.active {
                    Style::new().bg(palette::SURFACE).fg(palette::ACCENT)
                } else {
                    Style::new().fg(palette::MUTED)
                };
                Span::styled(format!(" {} ", i + 1), style)
            })
            .collect();
        frame.render_widget(Line::from(spans), area);
        Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        }
    }

    fn add_pane(&mut self) -> PaneId {
        let id = self.next_id;
        self.next_id += 1;
        self.panes.insert(id, Pane::new());
        id
    }

    fn start(&mut self, id: PaneId) -> Vec<Job> {
        match self.panes.get_mut(&id) {
            Some(pane) => pane.start(self.spawner.as_ref(), id),
            None => vec![],
        }
    }
}
