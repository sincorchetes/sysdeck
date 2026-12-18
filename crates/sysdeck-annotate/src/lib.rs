//! What is drawn over a screenshot before it is kept (see `docs/design/screenshots.md`): a
//! bounded list of operations with undo and redo, and the pixels they make. It has no
//! graphics and no fonts: the text is drawn by whoever calls [`render`], and so what is
//! decided here can be tested whole.

#![forbid(unsafe_code)]

mod document;
mod editor;
mod effects;
mod keys;
mod model;
mod render;
mod shapes;
mod surface;
#[cfg(test)]
mod testing;

pub use document::{
    Document, MOST_CHARACTERS, MOST_OPERATIONS, MOST_POINTS, Refused, SIZES, WIDTHS, fits,
};
pub use editor::Editor;
pub use keys::{Key, Outcome, Tool};
pub use model::{Op, Point, Rgb, Style, Text};
pub use render::render;
pub use surface::Surface;
