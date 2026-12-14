//! The solid rectangles of the grid: backgrounds, underlines, the lines and blocks of boxes and
//! the cursor. What a row gives is kept while the row and the size of its cells stay as they were.

use glyphon::CustomGlyph;

use crate::{
    boxes,
    grid::{BACKGROUND, Cell, FOREGROUND, Rgb, Row},
    render::CellSize,
    srgb::color,
};

fn rectangle(left: f32, top: f32, width: f32, height: f32, rgb: Rgb) -> CustomGlyph {
    CustomGlyph {
        id: 0,
        left,
        top,
        width,
        height,
        color: Some(color(rgb)),
        snap_to_physical_pixel: true,
        metadata: 0,
    }
}

fn position(row: u16, col: u16, size: CellSize) -> (f32, f32) {
    (f32::from(col) * size.width, f32::from(row) * size.height)
}

fn backgrounds(cells: &[Cell], size: CellSize) -> Vec<CustomGlyph> {
    let CellSize { width, height } = size;
    let mut found = Vec::new();
    for cell in cells {
        let (left, top) = position(cell.row, cell.col, size);
        let across = width * f32::from(cell.width);
        if cell.background != BACKGROUND {
            // A pixel more, so neighbors leave no seam between them.
            found.push(rectangle(left, top, across + 1.0, height, cell.background));
        }
        if cell.underline {
            let line = top + height - 2.0;
            found.push(rectangle(left, line, across, 1.0, cell.foreground));
        }
    }
    found
}

fn box_parts(cells: &[Cell], size: CellSize) -> Vec<CustomGlyph> {
    let CellSize { width, height } = size;
    let mut found = Vec::new();
    for cell in cells {
        let Some(parts) = boxes::parts(&cell.text, width, height) else {
            continue;
        };
        let (left, top) = position(cell.row, cell.col, size);
        for (x, y, across, tall) in parts {
            let (x, y) = (left + x * width, top + y * height);
            let (across, tall) = ((across * width).ceil(), (tall * height).ceil());
            found.push(rectangle(x, y, across, tall, cell.foreground));
        }
    }
    found
}

struct Kept {
    fingerprint: u64,
    size: CellSize,
    backgrounds: Vec<CustomGlyph>,
    boxes: Vec<CustomGlyph>,
}

impl Kept {
    fn of(row: &Row, size: CellSize) -> Self {
        Self {
            fingerprint: row.fingerprint,
            size,
            backgrounds: backgrounds(&row.cells, size),
            boxes: box_parts(&row.cells, size),
        }
    }

    fn is_of(&self, row: &Row, size: CellSize) -> bool {
        self.fingerprint == row.fingerprint && self.size == size
    }
}

#[derive(Default)]
pub struct Rectangles {
    rows: Vec<Option<Kept>>,
    all: Vec<CustomGlyph>,
}

impl Rectangles {
    /// The rectangles of the frame in the order they are drawn: every background, then the
    /// boxes over them, then the cursor.
    pub fn of(
        &mut self,
        rows: &[Row],
        size: CellSize,
        cursor: Option<(u16, u16)>,
    ) -> &[CustomGlyph] {
        self.rows.resize_with(rows.len(), || None);
        for (slot, row) in self.rows.iter_mut().zip(rows) {
            if !slot.as_ref().is_some_and(|kept| kept.is_of(row, size)) {
                *slot = Some(Kept::of(row, size));
            }
        }
        self.all.clear();
        let kept = || self.rows.iter().flatten();
        self.all
            .extend(kept().flat_map(|k| k.backgrounds.iter().cloned()));
        self.all
            .extend(kept().flat_map(|k| k.boxes.iter().cloned()));
        if let Some((row, col)) = cursor {
            let (left, top) = position(row, col, size);
            let (width, height) = (size.width, size.height);
            self.all
                .push(rectangle(left, top + height - 3.0, width, 3.0, FOREGROUND));
        }
        &self.all
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use super::*;
    use crate::grid::Grid;

    const SIZE: CellSize = CellSize {
        width: 9.0,
        height: 18.0,
    };

    fn parser(bytes: &[u8]) -> vt100::Parser {
        let rows = NonZeroU16::new(4).unwrap();
        let cols = NonZeroU16::new(20).unwrap();
        let mut parser = vt100::Parser::new(rows, cols, 0);
        parser.process(bytes);
        parser
    }

    /// What a frame gives with nothing kept from the one before.
    fn fresh(parser: &vt100::Parser, size: CellSize) -> String {
        let mut rectangles = Rectangles::default();
        let rows = Grid::default().update(parser.screen()).to_vec();
        format!("{:?}", rectangles.of(&rows, size, None))
    }

    #[test]
    fn kept_rectangles_are_those_of_a_fresh_frame_after_each_change() {
        let mut screen = parser(b"\x1b[41mab\x1b[0m\r\n\xe2\x94\x80\xe2\x96\x88 \x1b[4mu");
        let (mut grid, mut kept) = (Grid::default(), Rectangles::default());
        let changes: [&[u8]; 4] = [
            b"",
            b"\x1b[1;1H\x1b[44mz",
            b"\x1b[3;1H\xe2\x94\x82",
            b"\x1b[2J",
        ];
        for change in changes {
            screen.process(change);
            let rows = grid.update(screen.screen());
            let found = format!("{:?}", kept.of(rows, SIZE, None));
            assert_eq!(found, fresh(&screen, SIZE), "{change:?}");
        }
    }

    #[test]
    fn a_new_cell_size_makes_every_row_be_drawn_again() {
        let screen = parser(b"\x1b[41mab\x1b[0m");
        let (mut grid, mut kept) = (Grid::default(), Rectangles::default());
        let rows = grid.update(screen.screen());
        kept.of(rows, SIZE, None);
        let larger = CellSize {
            width: 10.0,
            height: 20.0,
        };
        assert_eq!(
            format!("{:?}", kept.of(rows, larger, None)),
            fresh(&screen, larger)
        );
    }

    #[test]
    fn backgrounds_come_first_then_boxes_then_the_cursor() {
        // A row of boxes above a row with a background: the backgrounds are still under them.
        let screen = parser("\u{2500}\r\n\x1b[41m ".as_bytes());
        let (mut grid, mut kept) = (Grid::default(), Rectangles::default());
        let found = kept.of(grid.update(screen.screen()), SIZE, Some((3, 0)));
        let tops: Vec<f32> = found.iter().map(|r| r.top).collect();
        // The red background of the second row, the two arms of the line, the cursor.
        assert_eq!(tops, [18.0, 8.0, 8.0, 18.0 * 3.0 + 15.0]);
    }
}
