//! A document drawn over the pixels of its picture.

use crate::document::Document;
use crate::effects::{blur, pixelate};
use crate::model::{Op, Text};
use crate::shapes::{arrow, ellipse, free, rectangle};
use crate::surface::Surface;

/// Draws every operation, first to last, over the pixels. Text is drawn by `write`, which
/// has the fonts. Nothing is drawn if the pixels are not those of the document's picture.
pub fn render(document: &Document, pixels: &mut [u8], write: &mut dyn FnMut(&Text, &mut Surface)) {
    let Some(mut surface) = Surface::new(pixels, document.width(), document.height()) else {
        return;
    };
    for op in document.operations() {
        match op {
            Op::Line { from, to, style } => {
                surface.line(*from, *to, style.width, style.color);
            }
            Op::Arrow { from, to, style } => arrow(&mut surface, *from, *to, *style),
            Op::Rect {
                from,
                to,
                style,
                filled,
            } => rectangle(&mut surface, *from, *to, *style, *filled),
            Op::Ellipse {
                from,
                to,
                style,
                filled,
            } => ellipse(&mut surface, *from, *to, *style, *filled),
            Op::Free { points, style } => free(&mut surface, points, *style),
            Op::Text(text) => write(text, &mut surface),
            Op::Pixelate { from, to } => pixelate(&mut surface, *from, *to),
            Op::Blur { from, to } => blur(&mut surface, *from, *to),
        }
    }
}

#[cfg(test)]
mod tests;
