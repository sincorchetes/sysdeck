//! Braille graphs, as in btop: each character cell is two readings wide and four dots
//! tall, and the newest reading sits at the right edge.

use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};

const DOTS_PER_CELL: usize = 4;
const READINGS_PER_CELL: usize = 2;
const BRAILLE_BLANK: u32 = 0x2800;
/// The braille bit of each dot of a cell's left and right column, top to bottom.
const LEFT: [u32; DOTS_PER_CELL] = [0x01, 0x02, 0x04, 0x40];
const RIGHT: [u32; DOTS_PER_CELL] = [0x08, 0x10, 0x20, 0x80];

/// `rows` lines of `width` cells drawing `values` (0 to `max`), each cell colored by
/// `paint` from how high (0 to 1) its taller reading reaches. Fewer readings than fit
/// leave the left side empty.
pub fn lines(
    values: &[f64],
    max: f64,
    width: usize,
    rows: usize,
    paint: fn(f64) -> Color,
) -> Vec<Line<'static>> {
    let tall = rows * DOTS_PER_CELL;
    let heights = heights(values, max, width * READINGS_PER_CELL, tall);
    (0..rows)
        .map(|row| {
            let from_bottom = rows - 1 - row;
            let cells = heights.chunks(READINGS_PER_CELL).map(|pair| {
                let (left, right) = (pair[0], pair[1]);
                let reach = left.max(right) as f64 / tall as f64;
                Span::styled(
                    cell(left, right, from_bottom).to_string(),
                    Style::new().fg(paint(reach)),
                )
            });
            Line::from(cells.collect::<Vec<_>>())
        })
        .collect()
}

/// How many dots tall each of the last `columns` readings is, padded with zeros on the
/// left when there are fewer.
fn heights(values: &[f64], max: f64, columns: usize, tall: usize) -> Vec<usize> {
    let shown = &values[values.len().saturating_sub(columns)..];
    let mut heights = vec![0; columns - shown.len()];
    heights.extend(
        shown
            .iter()
            .map(|value| (fraction(*value, max) * tall as f64).round() as usize),
    );
    heights
}

fn fraction(value: f64, max: f64) -> f64 {
    if max > 0.0 {
        (value / max).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The braille character of the cell `from_bottom` rows above the bottom one.
fn cell(left: usize, right: usize, from_bottom: usize) -> char {
    let bits = lit(&LEFT, left, from_bottom) + lit(&RIGHT, right, from_bottom);
    char::from_u32(BRAILLE_BLANK + bits).unwrap_or(' ')
}

/// The bits of one column's dots that are filled in that cell, filling from the bottom.
fn lit(dots: &[u32; DOTS_PER_CELL], height: usize, from_bottom: usize) -> u32 {
    let filled = height
        .saturating_sub(from_bottom * DOTS_PER_CELL)
        .min(DOTS_PER_CELL);
    dots[DOTS_PER_CELL - filled..].iter().sum()
}

#[cfg(test)]
mod tests;
