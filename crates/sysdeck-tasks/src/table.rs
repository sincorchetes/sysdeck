//! Lays the cells of a row out in fixed-width columns.

use crate::cells::Cells;

/// Widths of the numeric columns: CPU, memory, tasks, disk read, disk write, network in,
/// network out. A rate such as `123.4 MiB/s` takes eleven.
const WIDTHS: [usize; 7] = [7, 10, 6, 11, 11, 11, 11];
const GAP: usize = 2;
/// The service column never gets narrower than this, even on a tiny terminal.
const MIN_NAME: usize = 12;

/// Width left for the service name in a table `total` columns wide.
pub fn name_width(total: u16) -> usize {
    name_width_for(total, &WIDTHS)
}

/// Width left for the name in a table `total` columns wide whose other columns are
/// `widths` wide.
pub fn name_width_for(total: u16, widths: &[usize]) -> usize {
    let numeric = widths.iter().sum::<usize>() + GAP * widths.len();
    usize::from(total).saturating_sub(numeric).max(MIN_NAME)
}

/// One row as text: the name padded or cut to `name_width`, the numbers right-aligned.
pub fn line(name_width: usize, cells: &Cells) -> String {
    columns(name_width, cells, &WIDTHS).concat()
}

/// The columns of a row, one text each: the name padded or cut to `name_width`, then each
/// other cell right-aligned in its width, with the gap that goes before it. Joined they
/// are the row; apart they can each be given a style.
pub fn columns(name_width: usize, cells: &[String], widths: &[usize]) -> Vec<String> {
    let mut out = vec![fit(&cells[0], name_width)];
    for (cell, width) in cells[1..].iter().zip(widths) {
        out.push(format!("{}{cell:>width$}", " ".repeat(GAP)));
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
