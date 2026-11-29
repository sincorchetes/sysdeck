//! Lays the cells of a row out in fixed-width columns.

use crate::cells::Cells;

/// Widths of the numeric columns: CPU, memory, tasks, I/O read, I/O write.
const WIDTHS: [usize; 5] = [7, 10, 6, 10, 10];
const GAP: usize = 2;
/// The service column never gets narrower than this, even on a tiny terminal.
const MIN_NAME: usize = 12;

/// Width left for the service name in a table `total` columns wide.
pub fn name_width(total: u16) -> usize {
    let numeric = WIDTHS.iter().sum::<usize>() + GAP * WIDTHS.len();
    usize::from(total).saturating_sub(numeric).max(MIN_NAME)
}

/// One row as text: the name padded or cut to `name_width`, the numbers right-aligned.
pub fn line(name_width: usize, cells: &Cells) -> String {
    let mut out = fit(&cells[0], name_width);
    for (cell, width) in cells[1..].iter().zip(WIDTHS) {
        out.push_str(&" ".repeat(GAP));
        out.push_str(&format!("{cell:>width$}"));
    }
    out
}

/// Pads `text` to `width` characters, or cuts it and ends it with `…`.
pub(crate) fn fit(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return format!("{text:<width$}");
    }
    let kept: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}…")
}

#[cfg(test)]
mod tests;
