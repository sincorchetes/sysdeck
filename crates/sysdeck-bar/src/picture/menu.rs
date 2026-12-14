//! The menu of an app of the tray, in the colors of the user's profile: the same panels the
//! notifications and the dashboard draw, a line of the accent around the base color, and the
//! chosen entry marked as the active workspace is.

use sysdeck_canvas::{Canvas, color};
use sysdeck_tray::{Entry, Kind, MENU_ICON, Toggle};

use super::{Painter, SIZE};
use crate::menu::shape::{Panel, Row};
use crate::menu::{Open, Shape};

/// What the line of a panel takes, and what is left of the side of an entry before its text.
const EDGE: i32 = 2;
const SIDE: f32 = 10.0;
/// Where the mark or the icon of an entry is, and the room it has.
const MARK: f32 = 20.0;
/// The room of the arrow of an entry that opens a submenu.
const ARROW: f32 = 20.0;
/// Between the label of an entry and its shortcut.
const GAP: f32 = 24.0;
/// The widest an entry is: what is longer is cut.
const WIDEST: f32 = 320.0;
const LEAST: f32 = 120.0;
/// From the top of an entry to the top of its text.
const TOP: i32 = 3;

impl Painter {
    /// Clears the canvas and draws the open panels, the first under the bar at `anchor`.
    /// Returns where they are, for finding what the pointer is on.
    pub fn menu(
        &mut self,
        canvas: &mut Canvas<'_>,
        open: &Open,
        screen: (f32, f32),
        anchor: f32,
    ) -> Shape {
        canvas.clear();
        let widths: Vec<f32> = (0..open.levels())
            .map(|level| self.panel_width(open, level))
            .collect();
        let shape = Shape::new(open, &widths, screen, anchor);
        for (level, panel) in shape.panels.iter().enumerate() {
            self.panel(canvas, open, level, panel);
        }
        shape
    }

    fn panel_width(&mut self, open: &Open, level: usize) -> f32 {
        let entries = open.entries(level);
        let arrow = if entries.iter().any(|e| !e.children.is_empty() || e.lazy) {
            ARROW
        } else {
            0.0
        };
        let (mut widest, mut keys) = (0.0_f32, 0.0_f32);
        for entry in entries.iter().filter(|e| e.kind == Kind::Normal) {
            widest = widest.max(self.measure(&entry.label, WIDEST));
            keys = keys.max(self.measure(&entry.shortcut, WIDEST));
        }
        let keys = if keys > 0.0 { keys + GAP } else { 0.0 };
        (SIDE * 2.0 + MARK + widest + keys + arrow).max(LEAST)
    }

    fn measure(&mut self, text: &str, room: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        self.writer.paragraph(text, SIZE, room, 1, false).width()
    }

    fn panel(&mut self, canvas: &mut Canvas<'_>, open: &Open, level: usize, panel: &Panel) {
        let [left, top, width, height] =
            [panel.left, panel.top, panel.width, panel.height].map(|n| n as u32);
        let edge = EDGE as u32;
        canvas.rounded(left, top, width, height, 5, color(self.colors.accent));
        let inside = (left + edge, top + edge, width - 2 * edge, height - 2 * edge);
        canvas.rounded(
            inside.0,
            inside.1,
            inside.2,
            inside.3,
            3,
            color(self.colors.base),
        );
        let chosen = open.chosen(level);
        for (at, (entry, row)) in open.entries(level).iter().zip(&panel.rows).enumerate() {
            self.entry(canvas, panel, row, entry, chosen == Some(at));
        }
    }

    fn entry(
        &mut self,
        canvas: &mut Canvas<'_>,
        panel: &Panel,
        row: &Row,
        entry: &Entry,
        chosen: bool,
    ) {
        let (left, top) = (panel.left as i32, row.top as i32);
        let (wide, high) = (panel.width as i32, row.height as i32);
        if entry.kind == Kind::Separator {
            let (inset, middle) = (SIDE as i32, high / 2);
            let line = color(self.colors.muted);
            canvas.rectangle(left + inset, top + middle, wide - 2 * inset, 1, line);
            return;
        }
        let ink = if !entry.enabled {
            color(self.colors.muted)
        } else if chosen {
            color(self.colors.base)
        } else {
            color(self.colors.text)
        };
        if chosen {
            let side = (EDGE + 1) as u32;
            let [x, y, w, h] = [
                left as u32 + side,
                top as u32,
                wide as u32 - 2 * side,
                high as u32,
            ];
            canvas.rounded(x, y, w, h, 3, color(self.colors.accent));
        }
        self.mark_or_icon(canvas, entry, (left + SIDE as i32, top), high, ink);
        let opens = !entry.children.is_empty() || entry.lazy;
        let end = panel.width - SIDE - if opens { ARROW } else { 0.0 };
        let keys = self.measure(&entry.shortcut, WIDEST);
        let room = end - SIDE - MARK - if keys > 0.0 { keys + GAP } else { 0.0 };
        let mut line = self.writer.paragraph(&entry.label, SIZE, room, 1, false);
        let at = left + (SIDE + MARK) as i32;
        self.writer.draw(canvas, &mut line, at, top + TOP, ink);
        if keys > 0.0 {
            let mut line = self.writer.line(&entry.shortcut, SIZE);
            let at = left + (end - keys) as i32;
            self.writer.draw(canvas, &mut line, at, top + TOP, ink);
        }
        if opens {
            let mut arrow = self.writer.line("▸", SIZE);
            let at = left + wide - ARROW as i32;
            self.writer.draw(canvas, &mut arrow, at, top + TOP, ink);
        }
    }

    /// What goes before the label: the tick of an entry that is on, or else its icon.
    fn mark_or_icon(
        &mut self,
        canvas: &mut Canvas<'_>,
        entry: &Entry,
        at: (i32, i32),
        high: i32,
        ink: sysdeck_canvas::Color,
    ) {
        if let Some(mark) = entry.toggle.and_then(mark) {
            let mut line = self.writer.line(mark, SIZE);
            self.writer.draw(canvas, &mut line, at.0, at.1 + TOP, ink);
        } else if let Some(icon) = &entry.icon {
            let side = i32::try_from(MENU_ICON).unwrap_or(0);
            let source = (icon.width, icon.height);
            canvas.image(
                at.0,
                at.1 + (high - side) / 2,
                MENU_ICON,
                source,
                &icon.pixels,
            );
        }
    }
}

/// What shows that an entry is ticked: nothing when it is not.
fn mark(toggle: Toggle) -> Option<&'static str> {
    match toggle {
        Toggle::Check(true) => Some("✓"),
        Toggle::Radio(true) => Some("●"),
        Toggle::Check(false) | Toggle::Radio(false) => None,
    }
}

#[cfg(test)]
mod tests;
