//! The edges between tiled windows, taken with the pointer with no key held: the room around
//! the windows is ours, so the pointer over it, and a pixel into each window, holds the edge.

use sysdeck_compositor::input::pointer::{CursorIcon, CursorImageStatus};
use sysdeck_compositor::utils::{Logical, Point};
use sysdeck_wm_tree::{Direction, Rect, WindowId};

use crate::floating::{Drag, DragKind};
use crate::probe::ResizeProbe;
use crate::state::State;

/// How far from an edge the pointer holds it: the room around each window and a pixel more.
const GRAB: f64 = 3.0;

/// The edges of a window that the pointer is on.
struct Held {
    window: WindowId,
    area: Rect,
    horizontal: Option<Direction>,
    vertical: Option<Direction>,
}

/// Which of the two ends of a span the point is near, if it is within the span.
fn near(
    point: f64,
    (start, end): (f64, f64),
    (before, after): (Direction, Direction),
) -> Option<Direction> {
    if point < start - GRAB || point > end + GRAB {
        return None;
    }
    if (point - start).abs() <= GRAB {
        Some(before)
    } else if (point - end).abs() <= GRAB {
        Some(after)
    } else {
        None
    }
}

impl State {
    /// The edges of a tiled window that the point is on, only those that have another window
    /// on their other side. Not under a floating window.
    fn held_at(&self, at: Point<f64, Logical>) -> Option<Held> {
        if self.lock.is_locked() {
            return None;
        }
        let covered = self.hit(at).window;
        if covered.is_some_and(|id| self.desktop.floating_area(id).is_some()) {
            return None;
        }
        let scene = self.scene();
        scene
            .windows
            .iter()
            .filter(|placed| !placed.floating)
            .find_map(|placed| {
                let area = placed.area;
                // The title bar is part of the window as far as its edges go.
                let top = scene
                    .titles
                    .iter()
                    .find(|title| title.window == placed.window && !title.floating)
                    .map_or(area.y, |title| title.area.y);
                let right = area.x.saturating_add_unsigned(area.width);
                let bottom = area.y.saturating_add_unsigned(area.height);
                let across = (f64::from(area.x), f64::from(right));
                let down = (f64::from(top), f64::from(bottom));
                let has = |edge| self.desktop.has_edge(placed.window, edge);
                let horizontal = near(at.x, across, (Direction::Left, Direction::Right))
                    .filter(|_| (down.0 - GRAB..=down.1 + GRAB).contains(&at.y))
                    .filter(|&edge| has(edge));
                let vertical = near(at.y, down, (Direction::Up, Direction::Down))
                    .filter(|_| (across.0 - GRAB..=across.1 + GRAB).contains(&at.x))
                    .filter(|&edge| has(edge));
                (horizontal.is_some() || vertical.is_some()).then_some(Held {
                    window: placed.window,
                    area,
                    horizontal,
                    vertical,
                })
            })
    }

    /// Takes hold of the edges under the pointer, if there are any.
    pub fn start_edge_drag(&mut self, button: u32, at: Point<f64, Logical>) -> bool {
        let Some(held) = self.held_at(at) else {
            return false;
        };
        self.desktop.focus_window(held.window);
        self.drag = Some(Drag {
            window: held.window,
            kind: DragKind::Tile(held.horizontal, held.vertical),
            button,
            from: at,
            area: held.area,
            wanted: None,
            probe: ResizeProbe::default(),
        });
        self.arrange();
        true
    }

    /// The pointer shows that an edge can be taken, and goes back to what it was when it leaves.
    pub fn show_edge_cursor(&mut self, at: Point<f64, Logical>) {
        let shape = match self.drag {
            Some(_) => None,
            None => self
                .held_at(at)
                .map(|held| match (held.horizontal, held.vertical) {
                    (Some(_), None) => CursorIcon::ColResize,
                    (None, Some(_)) => CursorIcon::RowResize,
                    _ => CursorIcon::AllScroll,
                }),
        };
        match shape {
            Some(shape) => {
                self.cursor = CursorImageStatus::Named(shape);
                self.tile_resize.edge_cursor = true;
            }
            None if self.tile_resize.edge_cursor && self.drag.is_none() => {
                self.cursor = CursorImageStatus::default_named();
                self.tile_resize.edge_cursor = false;
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAN: (f64, f64) = (100.0, 200.0);
    const SIDES: (Direction, Direction) = (Direction::Left, Direction::Right);

    #[test]
    fn a_point_holds_the_end_it_is_near_and_nothing_in_the_middle() {
        assert_eq!(near(100.0, SPAN, SIDES), Some(Direction::Left));
        assert_eq!(near(97.0, SPAN, SIDES), Some(Direction::Left));
        assert_eq!(near(203.0, SPAN, SIDES), Some(Direction::Right));
        assert_eq!(near(150.0, SPAN, SIDES), None);
        assert_eq!(near(104.0, SPAN, SIDES), None);
    }

    #[test]
    fn a_point_away_from_the_span_holds_nothing() {
        assert_eq!(near(96.9, SPAN, SIDES), None);
        assert_eq!(near(203.1, SPAN, SIDES), None);
    }
}
