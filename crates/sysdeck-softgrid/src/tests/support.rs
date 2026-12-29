//! A surface in memory to draw on, and the screens to draw.

use std::num::NonZeroU16;

use sysdeck_canvas::{Canvas, Writer};

use crate::{CellSize, Rect, SoftGrid};

pub(super) const CELL: CellSize = CellSize {
    width: 8,
    height: 16,
};
const COLS: u32 = 20;
const ROWS: u32 = 4;
pub(super) const SURFACE: (u32, u32) = (COLS * CELL.width, ROWS * CELL.height);

pub(super) fn parser(bytes: &[u8]) -> vt100::Parser {
    let rows = NonZeroU16::new(ROWS as u16).unwrap();
    let cols = NonZeroU16::new(COLS as u16).unwrap();
    let mut parser = vt100::Parser::new(rows, cols, 0);
    parser.process(bytes);
    parser
}

/// A surface in memory, and what draws on it.
pub(super) struct Picture {
    pub(super) pixels: Vec<u8>,
    pub(super) soft: SoftGrid,
}

impl Picture {
    pub(super) fn new() -> Self {
        let bytes = SURFACE.0 * SURFACE.1 * 4;
        Self {
            pixels: vec![0; bytes as usize],
            soft: SoftGrid::with_cell(Writer::monospace(), 12.0, CELL),
        }
    }

    pub(super) fn draw(&mut self, parser: &vt100::Parser, cursor: Option<(u16, u16)>) -> Vec<Rect> {
        let mut canvas = Canvas::new(&mut self.pixels, SURFACE.0);
        self.soft
            .draw(&mut canvas, SURFACE, parser.screen(), cursor)
    }

    /// The color of a pixel, red first.
    pub(super) fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let start = ((y * SURFACE.0 + x) * 4) as usize;
        let [blue, green, red] = self.pixels[start..start + 3] else {
            unreachable!()
        };
        [red, green, blue]
    }
}

pub(super) fn whole() -> Rect {
    Rect {
        left: 0,
        top: 0,
        width: SURFACE.0,
        height: SURFACE.1,
    }
}

pub(super) fn rows(first: u32, count: u32) -> Rect {
    Rect {
        left: 0,
        top: first * CELL.height,
        width: SURFACE.0,
        height: count * CELL.height,
    }
}
