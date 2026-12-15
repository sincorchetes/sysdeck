//! Where the panels of an open menu are on the screen and what is under the pointer. It
//! depends on how wide each panel is, which the painter measures, so it can be tested alone.

use sysdeck_tray::Kind;

use super::Open;
use crate::picture::HEIGHT;

/// The height of an entry and of a separator.
pub const ROW: f32 = 22.0;
pub const SEPARATOR: f32 = 7.0;
/// What is left between the edge of a panel and its first entry, above and below.
pub const PAD: f32 = 5.0;
/// How much a submenu goes over the panel that opened it.
const OVERLAP: f32 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub top: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub rows: Vec<Row>,
}

/// What is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Entry {
        level: usize,
        index: usize,
    },
    /// A panel, but not an entry of it (its border, a separator).
    Panel,
    Outside,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shape {
    pub panels: Vec<Panel>,
}

impl Shape {
    /// The panels of `open` with the widths given, the first under the bar at `anchor`, on a
    /// screen of `screen`. A submenu opens at the right of its entry, or at the left if it
    /// would not fit.
    pub fn new(open: &Open, widths: &[f32], screen: (f32, f32), anchor: f32) -> Self {
        let mut panels: Vec<Panel> = Vec::new();
        for level in 0..open.levels() {
            let width = widths.get(level).copied().unwrap_or(0.0);
            let rows = rows(open, level);
            let height = rows.last().map_or(0.0, |r| r.top + r.height) + PAD;
            let (left, top) = match level
                .checked_sub(1)
                .and_then(|up| panels.get(up).zip(open.chosen(up)))
            {
                Some((parent, at)) => {
                    let beside = parent.left + parent.width - OVERLAP;
                    let left = if beside + width > screen.0 {
                        parent.left - width + OVERLAP
                    } else {
                        beside
                    };
                    (
                        left,
                        parent.rows.get(at).map_or(parent.top, |r| r.top - PAD),
                    )
                }
                None => (anchor, HEIGHT as f32),
            };
            let left = left.min(screen.0 - width).max(0.0);
            let top = top.min(screen.1 - height).max(0.0);
            let rows = rows
                .into_iter()
                .map(|r| Row {
                    top: r.top + top,
                    ..r
                })
                .collect();
            panels.push(Panel {
                left,
                top,
                width,
                height,
                rows,
            });
        }
        Self { panels }
    }

    /// Which half of the panel `level` is at `x`: `-1` for the left one, `1` for the right.
    pub fn side(&self, level: usize, x: f32) -> i8 {
        match self.panels.get(level) {
            Some(panel) if x < panel.left + panel.width / 2.0 => -1,
            _ => 1,
        }
    }

    /// The deepest panel is the one on top.
    pub fn hit(&self, x: f32, y: f32) -> Hit {
        for (level, panel) in self.panels.iter().enumerate().rev() {
            if x < panel.left
                || x >= panel.left + panel.width
                || y < panel.top
                || y >= panel.top + panel.height
            {
                continue;
            }
            let row = panel
                .rows
                .iter()
                .position(|r| y >= r.top && y < r.top + r.height);
            return row.map_or(Hit::Panel, |index| Hit::Entry { level, index });
        }
        Hit::Outside
    }
}

/// The rows of a panel counted from its own top.
fn rows(open: &Open, level: usize) -> Vec<Row> {
    let mut top = PAD;
    open.entries(level)
        .iter()
        .map(|entry| {
            let height = if entry.kind == Kind::Separator {
                SEPARATOR
            } else {
                ROW
            };
            let row = Row { top, height };
            top += height;
            row
        })
        .collect()
}

#[cfg(test)]
mod tests;
