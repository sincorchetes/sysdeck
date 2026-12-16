//! Where the panes of the active tab are on the screen: which one is under the pointer,
//! and which one lies next to another in a given direction.

use std::{cmp::Reverse, time::Instant};

use crossterm::event::{KeyModifiers, MouseEvent};
use ratatui::layout::{Position, Rect};

use super::Workspace;
use crate::{layout::PaneId, pane::Pane, tab_bar};

/// Where to look from the focused pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heading {
    Left,
    Right,
    Up,
    Down,
}

/// How much two ranges `start..end` overlap.
fn overlap(a: (u16, u16), b: (u16, u16)) -> u16 {
    a.1.min(b.1).saturating_sub(a.0.max(b.0))
}

/// Empty cells between `from` and `other` looking at `heading`, and how much of their
/// sides face each other. `None` if `other` is not that way, or only touches a corner.
fn gap_and_facing(from: Rect, other: Rect, heading: Heading) -> Option<(u16, u16)> {
    let rows = (from.top(), from.bottom());
    let cols = (from.left(), from.right());
    let (gap, facing) = match heading {
        Heading::Left => (
            from.left().checked_sub(other.right())?,
            overlap(rows, (other.top(), other.bottom())),
        ),
        Heading::Right => (
            other.left().checked_sub(from.right())?,
            overlap(rows, (other.top(), other.bottom())),
        ),
        Heading::Up => (
            from.top().checked_sub(other.bottom())?,
            overlap(cols, (other.left(), other.right())),
        ),
        Heading::Down => (
            other.top().checked_sub(from.bottom())?,
            overlap(cols, (other.left(), other.right())),
        ),
    };
    (facing > 0).then_some((gap, facing))
}

/// The pane next to `from` in the direction of `heading`: the nearest one, and among
/// those, the one that faces it the most (the first, if they tie).
pub fn toward(placed: &[(PaneId, Rect)], from: PaneId, heading: Heading) -> Option<PaneId> {
    let (_, here) = placed.iter().find(|(id, _)| *id == from)?;
    placed
        .iter()
        .filter(|(id, _)| *id != from)
        .filter_map(|(id, rect)| {
            gap_and_facing(*here, *rect, heading).map(|(gap, facing)| (*id, gap, facing))
        })
        .min_by_key(|(_, gap, facing)| (*gap, Reverse(*facing)))
        .map(|(id, _, _)| id)
}

impl Workspace {
    pub(super) fn pane_at(&self, column: u16, row: u16) -> Option<PaneId> {
        let at = Position::new(column, row);
        self.placed
            .iter()
            .find(|(_, rect)| rect.contains(at))
            .map(|(id, _)| *id)
    }

    /// A click on a label of the bar of tabs shows that tab. Says whether it was one.
    pub fn click_tab(&mut self, column: u16, row: u16) -> bool {
        let titles = self.tab_titles();
        let Some(index) = tab_bar::tab_at(&titles, self.bar, column, row) else {
            return false;
        };
        self.active = index;
        true
    }

    /// A click with Ctrl on a web address opens it. Says whether it did; then nothing else
    /// happens with that click: no focus change and no selection.
    pub fn click_link(&mut self, mouse: MouseEvent) -> bool {
        if !mouse.modifiers.contains(KeyModifiers::CONTROL) {
            return false;
        }
        let (column, row) = (mouse.column, mouse.row);
        let url = self
            .pane_at(column, row)
            .and_then(|id| self.panes.get(&id))
            .and_then(|pane| pane.link_at(column, row));
        let Some(url) = url else {
            return false;
        };
        // A browser that does not start leaves nothing to tell: the click did what it could.
        let _ = self.spawner.open_link(&url);
        true
    }

    /// The mouse button went down: the pane under it takes the focus and starts a
    /// selection, and no other pane keeps one.
    pub fn press_at(&mut self, column: u16, row: u16) {
        let double = self.clicks.is_double(Instant::now(), column, row);
        self.dragging = self.pane_at(column, row);
        self.panes.values_mut().for_each(Pane::clear_selection);
        let Some(id) = self.dragging else {
            return;
        };
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.focused = id;
        }
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.begin_selection(column, row);
            if double {
                pane.select_word(column, row);
            }
        }
    }

    /// The mouse moved with the button down: the selection grows to the pointer, even
    /// when it has left the pane.
    pub fn drag_to(&mut self, column: u16, row: u16) {
        if let Some(id) = self.dragging
            && let Some(pane) = self.panes.get_mut(&id)
        {
            pane.extend_selection(column, row);
        }
    }

    /// The mouse button came up. The selection is dropped and its text is returned so
    /// that it can be copied: `None` if the button was not being held in a pane, or if
    /// it went down and up on the same cell, which selects nothing.
    pub fn release(&mut self) -> Option<String> {
        let id = self.dragging.take()?;
        let pane = self.panes.get_mut(&id)?;
        let text = pane.selected_text();
        pane.clear_selection();
        text
    }

    /// Moves the history of the pane under the mouse, whether it has the focus or not.
    pub fn scroll_at(&mut self, column: u16, row: u16, up: bool, lines: usize) {
        if let Some(id) = self.pane_at(column, row)
            && let Some(pane) = self.panes.get_mut(&id)
        {
            pane.scroll_by(up, lines);
        }
    }

    /// Moves the focus to the pane next to the focused one. `false` if there is none
    /// that way, and the focus stays.
    pub fn focus_toward(&mut self, heading: Heading) -> bool {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return false;
        };
        match toward(&self.placed, tab.focused, heading) {
            Some(id) => {
                tab.focused = id;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ```text
    /// +---+---+
    /// | 1 | 2 |
    /// |   +---+
    /// |   | 3 |
    /// +---+---+
    /// ```
    fn grid() -> Vec<(PaneId, Rect)> {
        vec![
            (1, Rect::new(0, 0, 10, 10)),
            (2, Rect::new(10, 0, 10, 5)),
            (3, Rect::new(10, 5, 10, 5)),
        ]
    }

    #[test]
    fn the_pane_next_to_another_is_found_in_each_direction() {
        let placed = grid();
        assert_eq!(toward(&placed, 1, Heading::Right), Some(2));
        assert_eq!(toward(&placed, 2, Heading::Left), Some(1));
        assert_eq!(toward(&placed, 3, Heading::Left), Some(1));
        assert_eq!(toward(&placed, 2, Heading::Down), Some(3));
        assert_eq!(toward(&placed, 3, Heading::Up), Some(2));
    }

    #[test]
    fn nothing_lies_beyond_an_edge() {
        let placed = grid();
        assert_eq!(toward(&placed, 1, Heading::Left), None);
        assert_eq!(toward(&placed, 1, Heading::Up), None);
        assert_eq!(toward(&placed, 1, Heading::Down), None);
        assert_eq!(toward(&placed, 2, Heading::Right), None);
        assert_eq!(toward(&placed, 2, Heading::Up), None);
        assert_eq!(toward(&placed, 3, Heading::Down), None);
    }

    #[test]
    fn of_two_candidates_the_one_that_faces_more_wins() {
        let placed = vec![
            (1, Rect::new(10, 3, 10, 10)),
            (2, Rect::new(0, 0, 10, 5)),
            (3, Rect::new(0, 5, 10, 8)),
        ];
        assert_eq!(toward(&placed, 1, Heading::Left), Some(3));
    }

    #[test]
    fn of_two_candidates_that_face_the_same_the_first_wins() {
        let placed = vec![
            (1, Rect::new(10, 0, 10, 10)),
            (2, Rect::new(0, 0, 10, 5)),
            (3, Rect::new(0, 5, 10, 5)),
        ];
        assert_eq!(toward(&placed, 1, Heading::Left), Some(2));
    }

    #[test]
    fn the_nearest_pane_wins_over_a_farther_one_that_faces_more() {
        let placed = vec![
            (1, Rect::new(20, 0, 10, 4)),
            (2, Rect::new(0, 0, 10, 10)),
            (3, Rect::new(12, 0, 8, 4)),
        ];
        assert_eq!(toward(&placed, 1, Heading::Left), Some(3));
    }

    #[test]
    fn a_pane_that_only_touches_a_corner_is_not_next_to_it() {
        let placed = vec![(1, Rect::new(0, 0, 10, 5)), (2, Rect::new(10, 5, 10, 5))];
        assert_eq!(toward(&placed, 1, Heading::Right), None);
        assert_eq!(toward(&placed, 1, Heading::Down), None);
    }

    #[test]
    fn an_unknown_pane_has_no_neighbor() {
        assert_eq!(toward(&grid(), 9, Heading::Left), None);
        assert_eq!(toward(&[], 1, Heading::Left), None);
    }
}
