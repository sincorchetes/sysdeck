//! One row of the grid painted into the pixels: its background, the cells that have a color or a
//! line of their own, the lines and blocks of boxes, the text, and the cursor.

use sysdeck_canvas::{Canvas, Color, Writer};
use sysdeck_grid::{BACKGROUND, Cell, FOREGROUND, Rgb, boxes};

use crate::CellSize;

/// The width the shaper may use for the text of one cell: far more than a cell, so that a glyph a
/// hair wider than its cell is not wrapped; the canvas cuts what falls outside the surface.
const ROOM: f32 = 4096.0;

/// Where a row is painted and how big its cells are.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    /// The number of the row, counting from the top.
    pub line: u16,
    /// The pixels across the surface.
    pub width: u32,
    pub size: CellSize,
    /// The size of the text, in pixels.
    pub font: f32,
}

fn color(rgb: Rgb) -> Color {
    Color::rgb(rgb[0], rgb[1], rgb[2])
}

/// A pixel position as a canvas takes it; what does not fit is cut at the edge.
fn at(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

/// Where a cell starts, in pixels.
fn origin(cell: &Cell, size: CellSize) -> (u32, u32) {
    (
        u32::from(cell.col).saturating_mul(size.width),
        u32::from(cell.row).saturating_mul(size.height),
    )
}

fn background(canvas: &mut Canvas<'_>, cell: &Cell, size: CellSize) {
    let (left, top) = origin(cell, size);
    let across = size.width.saturating_mul(u32::from(cell.width));
    if cell.background != BACKGROUND {
        // A pixel more, so neighbors leave no seam between them.
        let wide = at(across.saturating_add(1));
        let rgb = color(cell.background);
        canvas.rectangle(at(left), at(top), wide, at(size.height), rgb);
    }
    if cell.underline {
        let line = top.saturating_add(size.height.saturating_sub(2));
        canvas.rectangle(at(left), at(line), at(across), 1, color(cell.foreground));
    }
}

fn box_parts(canvas: &mut Canvas<'_>, cell: &Cell, size: CellSize) {
    let (width, height) = (size.width as f32, size.height as f32);
    let Some(parts) = boxes::parts(&cell.text, width, height) else {
        return;
    };
    let (left, top) = origin(cell, size);
    for (x, y, across, tall) in parts {
        let x = at(left).saturating_add((x * width) as i32);
        let y = at(top).saturating_add((y * height) as i32);
        let (across, tall) = (
            (across * width).ceil() as i32,
            (tall * height).ceil() as i32,
        );
        canvas.rectangle(x, y, across, tall, color(cell.foreground));
    }
}

fn text(canvas: &mut Canvas<'_>, writer: &mut Writer, cell: &Cell, place: Place) {
    if cell.text.trim().is_empty() || boxes::is_drawn(&cell.text) {
        return;
    }
    let line = writer.paragraph(&cell.text, place.font, ROOM, 1, cell.bold);
    let (left, top) = origin(cell, place.size);
    writer.draw(canvas, &line, at(left), at(top), color(cell.foreground));
}

/// Paints one row over what is there: all of it the background first, then its cells, then the
/// cursor if it is at `cursor` (its column) on this row.
pub(crate) fn row(
    canvas: &mut Canvas<'_>,
    writer: &mut Writer,
    place: Place,
    cells: &[Cell],
    cursor: Option<u16>,
) {
    let Place {
        line, width, size, ..
    } = place;
    let top = u32::from(line).saturating_mul(size.height);
    let all = (at(width), at(size.height));
    canvas.rectangle(0, at(top), all.0, all.1, color(BACKGROUND));
    for cell in cells {
        background(canvas, cell, size);
    }
    for cell in cells {
        box_parts(canvas, cell, size);
    }
    for cell in cells {
        text(canvas, writer, cell, place);
    }
    if let Some(column) = cursor {
        let left = u32::from(column).saturating_mul(size.width);
        let low = top.saturating_add(size.height.saturating_sub(3));
        canvas.rectangle(at(left), at(low), at(size.width), 3, color(FOREGROUND));
    }
}
