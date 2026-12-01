//! Paints the virtual screen into the frame's buffer.
//!
//! Cost is the visible area and nothing else: no allocation per cell (the symbol is
//! borrowed from the screen), cells that are empty and plain are not touched (ratatui
//! starts every frame from blank cells), and ratatui itself then sends the terminal only
//! the cells that changed since the last frame. A big window with a lot of text costs
//! one pass over its cells, not a repaint of the host terminal.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};

fn color(color: vt100::Color) -> Color {
    match color {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn style(cell: &vt100::Cell) -> Style {
    let flags = [
        (cell.bold(), Modifier::BOLD),
        (cell.dim(), Modifier::DIM),
        (cell.italic(), Modifier::ITALIC),
        (cell.underline(), Modifier::UNDERLINED),
        (cell.inverse(), Modifier::REVERSED),
    ];
    let modifiers = flags
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(Modifier::empty(), |all, (_, m)| all | m);
    Style::new()
        .fg(color(cell.fgcolor()))
        .bg(color(cell.bgcolor()))
        .add_modifier(modifiers)
}

fn is_plain_blank(cell: &vt100::Cell) -> bool {
    !cell.has_contents()
        && cell.fgcolor() == vt100::Color::Default
        && cell.bgcolor() == vt100::Color::Default
        && !cell.inverse()
        && !cell.underline()
}

/// Draws `screen` into `area`, clipped to it. The cursor is a reversed cell, shown only
/// on the live screen and only when the program wants it.
pub fn render(screen: &vt100::Screen, buffer: &mut Buffer, area: Rect) {
    let (rows, cols) = screen.size();
    let height = rows.get().min(area.height);
    let width = cols.get().min(area.width);
    for row in 0..height {
        for col in 0..width {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() || is_plain_blank(cell) {
                continue;
            }
            let symbol = if cell.has_contents() {
                cell.contents()
            } else {
                " "
            };
            buffer[(area.x + col, area.y + row)]
                .set_symbol(symbol)
                .set_style(style(cell));
        }
    }
    if screen.scrollback() == 0 && !screen.hide_cursor() {
        let (row, col) = screen.cursor_position();
        if row < height && col < width {
            buffer[(area.x + col, area.y + row)]
                .modifier
                .toggle(Modifier::REVERSED);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use super::*;

    fn parse(rows: u16, cols: u16, input: &[u8]) -> vt100::Parser {
        let n = |v| NonZeroU16::new(v).unwrap();
        let mut parser = vt100::Parser::new(n(rows), n(cols), 0);
        parser.process(input);
        parser
    }

    fn drawn(parser: &vt100::Parser, area: Rect) -> Buffer {
        let mut buffer = Buffer::empty(Rect::new(0, 0, area.x + area.width, area.y + area.height));
        render(parser.screen(), &mut buffer, area);
        buffer
    }

    #[test]
    fn text_lands_inside_the_area_with_its_colors() {
        let parser = parse(2, 8, b"\x1b[31mab\x1b[0m");
        let buffer = drawn(&parser, Rect::new(2, 1, 8, 2));
        assert_eq!(buffer[(2, 1)].symbol(), "a");
        assert_eq!(buffer[(2, 1)].fg, Color::Indexed(1));
        assert_eq!(buffer[(3, 1)].symbol(), "b");
        assert_eq!(buffer[(0, 0)].symbol(), " ");
    }

    #[test]
    fn attributes_and_true_color_are_kept() {
        let parser = parse(1, 8, b"\x1b[1;4;48;2;1;2;3mx");
        let cell = &drawn(&parser, Rect::new(0, 0, 8, 1))[(0, 0)];
        assert!(
            cell.modifier
                .contains(Modifier::BOLD | Modifier::UNDERLINED)
        );
        assert_eq!(cell.bg, Color::Rgb(1, 2, 3));
    }

    #[test]
    fn a_screen_bigger_than_the_area_is_clipped() {
        let parser = parse(3, 10, b"abcdefghij");
        let buffer = drawn(&parser, Rect::new(0, 0, 4, 1));
        let line: String = (0..4)
            .map(|x| buffer[(x, 0)].symbol().to_string())
            .collect();
        assert_eq!(line, "abcd");
    }

    #[test]
    fn the_cursor_is_a_reversed_cell_unless_hidden() {
        let shown = parse(1, 4, b"ab");
        assert!(
            drawn(&shown, Rect::new(0, 0, 4, 1))[(2, 0)]
                .modifier
                .contains(Modifier::REVERSED)
        );
        let hidden = parse(1, 4, b"ab\x1b[?25l");
        assert!(
            !drawn(&hidden, Rect::new(0, 0, 4, 1))[(2, 0)]
                .modifier
                .contains(Modifier::REVERSED)
        );
    }

    #[test]
    fn a_wide_character_is_drawn_once() {
        let parser = parse(1, 4, "世a".as_bytes());
        let buffer = drawn(&parser, Rect::new(0, 0, 4, 1));
        assert_eq!(buffer[(0, 0)].symbol(), "世");
        assert_eq!(buffer[(2, 0)].symbol(), "a");
    }
}
