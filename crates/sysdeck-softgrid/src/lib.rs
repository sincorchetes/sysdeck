//! A terminal screen drawn with the CPU into the pixels of a surface, for the greeter of the kiosk
//! when there is no GPU (`docs/design/kiosk.md`). Pixels are `ARGB8888` as `wl_shm` reads them.
//!
//! **Only the rows that changed are painted**, and what is painted is told as rectangles, so the
//! program can damage just those and a card that is slow to write (a full repaint costs 12 ms at
//! 1080p on the NVIDIA card that was measured) is asked for a few rows, not the whole screen. A row is
//! known to be the same by the fingerprint that `sysdeck-grid` keeps of it.

#![forbid(unsafe_code)]

mod paint;

use sysdeck_canvas::{Canvas, Writer};
use sysdeck_grid::Grid;

use paint::Place;

/// The size of a cell, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSize {
    pub width: u32,
    pub height: u32,
}

/// A part of the surface that was painted: where it starts and how big it is, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// The sizes of text that are drawn: the shaper stops the program at a line of no height, and a size
/// that is not a number is no size.
const SMALLEST_FONT: f32 = 1.0;
const LARGEST_FONT: f32 = 512.0;

/// A size of text that can be drawn. A type and not a function that returns a number, so that the
/// size handed to the shaper cannot be swapped for another by a test of mutation: the shaper does not
/// come back from a negative one.
struct Font(f32);

impl Font {
    fn new(raw: f32) -> Self {
        Self(if raw.is_finite() {
            raw.clamp(SMALLEST_FONT, LARGEST_FONT)
        } else {
            SMALLEST_FONT
        })
    }
}

/// The cell that text of `font` pixels takes: a line is 1.4 times the size, as `Writer` makes it, and
/// the width is that of an `M`, or 0.6 of the size when no font could be loaded.
pub fn measure(writer: &mut Writer, font: f32) -> CellSize {
    let font = Font::new(font).0;
    CellSize {
        width: width_of(writer.line("M", font).width(), font),
        height: ((font * 1.4).ceil() as u32).max(1),
    }
}

/// The width of a cell from what an `M` measured, or 0.6 of the size if it measured nothing.
fn width_of(advance: f32, font: f32) -> u32 {
    let advance = if advance >= 1.0 { advance } else { font * 0.6 };
    (advance.round() as u32).max(1)
}

/// What was painted of the last screen: which rows, the cursor, and the size of the surface.
pub struct SoftGrid {
    writer: Writer,
    grid: Grid,
    font: f32,
    cell: CellSize,
    /// The fingerprint of each row as it is on the surface; `None` where it is not known.
    painted: Vec<Option<u64>>,
    cursor: Option<(u16, u16)>,
    surface: (u32, u32),
}

impl SoftGrid {
    /// Text of `font` pixels, in the monospace font of the system.
    pub fn new(font: f32) -> Self {
        let mut writer = Writer::monospace();
        let cell = measure(&mut writer, font);
        Self::with_cell(writer, font, cell)
    }

    /// The same with a cell that is given, so that what is painted does not depend on the fonts of
    /// the machine.
    pub fn with_cell(writer: Writer, font: f32, cell: CellSize) -> Self {
        Self {
            writer,
            grid: Grid::default(),
            font: Font::new(font).0,
            cell,
            painted: Vec::new(),
            cursor: None,
            surface: (0, 0),
        }
    }

    pub fn cell(&self) -> CellSize {
        self.cell
    }

    /// How many columns and rows of cells fit in a surface of this many pixels.
    pub fn fits(&self, (width, height): (u32, u32)) -> (u16, u16) {
        let count = |pixels: u32, of: u32| u16::try_from(pixels / of.max(1)).unwrap_or(u16::MAX);
        (
            count(width, self.cell.width),
            count(height, self.cell.height),
        )
    }

    /// Paints `screen` into `canvas`, a surface of `surface` pixels (width, height), and gives
    /// what was painted: nothing when nothing changed. The first call, and the first one after the
    /// surface or the number of rows changes, paints it all.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<'_>,
        surface: (u32, u32),
        screen: &vt100::Screen,
        cursor: Option<(u16, u16)>,
    ) -> Vec<Rect> {
        let rows = self.grid.update(screen);
        if surface != self.surface || rows.len() != self.painted.len() {
            self.painted = vec![None; rows.len()];
            self.surface = surface;
        }
        if self.cursor != cursor {
            // The rows the cursor left and came to are painted again, whatever they hold.
            for moved in [self.cursor, cursor].into_iter().flatten() {
                if let Some(slot) = self.painted.get_mut(usize::from(moved.0)) {
                    *slot = None;
                }
            }
            self.cursor = cursor;
        }
        let place = |line| Place {
            line,
            width: surface.0,
            size: self.cell,
            font: self.font,
        };
        let mut lines = Vec::new();
        for (line, (row, slot)) in (0u16..).zip(rows.iter().zip(&mut self.painted)) {
            if *slot == Some(row.fingerprint) {
                continue;
            }
            let at_cursor = cursor.filter(|c| c.0 == line).map(|c| c.1);
            paint::row(canvas, &mut self.writer, place(line), &row.cells, at_cursor);
            *slot = Some(row.fingerprint);
            lines.push(line);
        }
        joined(&lines, surface.0, self.cell)
    }
}

/// The rows that were painted, as rectangles; rows one under another are one rectangle.
fn joined(lines: &[u16], width: u32, cell: CellSize) -> Vec<Rect> {
    let mut found: Vec<(u16, u16)> = Vec::new();
    for line in lines {
        match found.last_mut() {
            Some((_, last)) if last.checked_add(1) == Some(*line) => *last = *line,
            _ => found.push((*line, *line)),
        }
    }
    found
        .into_iter()
        .map(|(first, last)| Rect {
            left: 0,
            top: u32::from(first).saturating_mul(cell.height),
            width,
            height: u32::from(last - first)
                .saturating_add(1)
                .saturating_mul(cell.height),
        })
        .collect()
}

#[cfg(test)]
mod tests;
