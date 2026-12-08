//! What is drawn, taken from the virtual screen: cells with their colors, and the cursor.

pub type Rgb = [u8; 3];

/// The colors for what the program leaves at its default (Catppuccin Mocha).
pub const BACKGROUND: Rgb = [0x1e, 0x1e, 0x2e];
pub const FOREGROUND: Rgb = [0xcd, 0xd6, 0xf4];

/// The sixteen colors a program names by number.
const NAMED: [Rgb; 16] = [
    [0x45, 0x47, 0x5a],
    [0xf3, 0x8b, 0xa8],
    [0xa6, 0xe3, 0xa1],
    [0xf9, 0xe2, 0xaf],
    [0x89, 0xb4, 0xfa],
    [0xf5, 0xc2, 0xe7],
    [0x94, 0xe2, 0xd5],
    [0xba, 0xc2, 0xde],
    [0x58, 0x5b, 0x70],
    [0xf3, 0x8b, 0xa8],
    [0xa6, 0xe3, 0xa1],
    [0xf9, 0xe2, 0xaf],
    [0x89, 0xb4, 0xfa],
    [0xf5, 0xc2, 0xe7],
    [0x94, 0xe2, 0xd5],
    [0xa6, 0xad, 0xc8],
];

/// The 256 colors of xterm: the named ones, a 6×6×6 cube and 24 grays.
pub fn indexed(index: u8) -> Rgb {
    match index {
        0..=15 => NAMED[usize::from(index)],
        16..=231 => {
            let n = index - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            [level(n / 36), level(n / 6 % 6), level(n % 6)]
        }
        _ => [8 + 10 * (index - 232); 3],
    }
}

fn color(color: vt100::Color, default: Rgb) -> Rgb {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Idx(index) => indexed(index),
        vt100::Color::Rgb(r, g, b) => [r, g, b],
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub row: u16,
    pub col: u16,
    /// Columns it takes: 2 for wide characters.
    pub width: u16,
    pub text: String,
    pub foreground: Rgb,
    pub background: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

fn cell(found: &vt100::Cell, row: u16, col: u16) -> Cell {
    let mut foreground = color(found.fgcolor(), FOREGROUND);
    let mut background = color(found.bgcolor(), BACKGROUND);
    if found.inverse() {
        std::mem::swap(&mut foreground, &mut background);
    }
    if found.dim() {
        foreground = std::array::from_fn(|i| {
            ((u16::from(foreground[i]) + u16::from(background[i])) / 2) as u8
        });
    }
    Cell {
        row,
        col,
        width: if found.is_wide() { 2 } else { 1 },
        text: found.contents().to_string(),
        foreground,
        background,
        bold: found.bold(),
        italic: found.italic(),
        underline: found.underline(),
    }
}

/// Every cell that shows something: text, a color of its own or a line under it.
pub fn cells(screen: &vt100::Screen) -> Vec<Cell> {
    let (rows, cols) = screen.size();
    let (rows, cols) = (u16::from(rows), u16::from(cols));
    (0..rows)
        .flat_map(|row| (0..cols).map(move |col| (row, col)))
        .filter_map(|(row, col)| {
            let found = screen.cell(row, col)?;
            if found.is_wide_continuation() {
                return None;
            }
            let found = cell(found, row, col);
            let blank = found.text.trim().is_empty();
            let plain = found.background == BACKGROUND && !found.underline;
            (!(blank && plain)).then_some(found)
        })
        .collect()
}

/// Where the cursor is, unless the program hides it.
pub fn cursor(screen: &vt100::Screen) -> Option<(u16, u16)> {
    (!screen.hide_cursor() && screen.scrollback() == 0).then(|| screen.cursor_position())
}

#[cfg(test)]
mod tests;
