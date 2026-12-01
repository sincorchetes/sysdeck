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

/// The color the program set, or `None` for the default one: that is left to whatever the
/// shell painted under the pane, so the terminal wears sysdeck's palette instead of
/// punching a hole of the host terminal's own background through it.
fn color(color: vt100::Color) -> Option<Color> {
    match color {
        vt100::Color::Default => None,
        vt100::Color::Idx(i) => Some(Color::Indexed(i)),
        vt100::Color::Rgb(r, g, b) => Some(Color::Rgb(r, g, b)),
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
    let modifiers: Modifier = flags
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, modifier)| modifier)
        .collect();
    Style {
        fg: color(cell.fgcolor()),
        bg: color(cell.bgcolor()),
        ..Style::new()
    }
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

    use ratatui::buffer::Cell;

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
    fn default_colors_keep_what_the_shell_painted_underneath() {
        let (base, text) = (Color::Rgb(30, 30, 46), Color::Rgb(205, 214, 244));
        let parser = parse(1, 6, b"ab\x1b[44mc");
        let area = Rect::new(0, 0, 6, 1);
        let mut buffer = Buffer::empty(area);
        buffer.set_style(area, Style::new().bg(base).fg(text));
        render(parser.screen(), &mut buffer, area);

        let letter = &buffer[(0, 0)];
        assert_eq!((letter.symbol(), letter.bg, letter.fg), ("a", base, text));
        assert_eq!(
            buffer[(2, 0)].bg,
            Color::Indexed(4),
            "a color it set is kept"
        );
        assert_eq!(buffer[(5, 0)].bg, base, "empty cells stay untouched");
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

    fn filled(width: u16, height: u16) -> Buffer {
        let area = Rect::new(0, 0, width, height);
        let mut buffer = Buffer::empty(area);
        for y in 0..height {
            buffer.set_string(0, y, "x".repeat(usize::from(width)), Style::new());
        }
        buffer
    }

    #[test]
    fn plain_blank_cells_leave_what_was_there() {
        let parser = parse(2, 4, b"\x1b[?25l");
        let mut buffer = filled(4, 2);
        render(parser.screen(), &mut buffer, Rect::new(0, 0, 4, 2));
        assert_eq!(buffer[(0, 0)].symbol(), "x");
        assert_eq!(buffer[(3, 1)].symbol(), "x");
    }

    #[test]
    fn blank_cells_that_have_a_look_of_their_own_are_painted() {
        type Shows = fn(&Cell) -> bool;
        let cases: [(&[u8], Shows); 3] = [
            (b"\x1b[44m\x1b[K", |c| c.bg == Color::Indexed(4)),
            (b"\x1b[7m\x1b[K", |c| {
                c.modifier.contains(Modifier::REVERSED)
            }),
            (b"\x1b[4m\x1b[K", |c| {
                c.modifier.contains(Modifier::UNDERLINED)
            }),
        ];
        for (input, shows) in cases {
            let mut with_look = b"\x1b[?25l".to_vec();
            with_look.extend_from_slice(input);
            let parser = parse(1, 4, &with_look);
            let mut buffer = filled(4, 1);
            render(parser.screen(), &mut buffer, Rect::new(0, 0, 4, 1));
            assert_eq!(buffer[(0, 0)].symbol(), " ", "{input:?}");
            assert!(shows(&buffer[(0, 0)]), "{input:?}");
        }
    }

    #[test]
    fn the_second_half_of_a_wide_character_is_not_painted_over_it() {
        let parser = parse(1, 4, "\x1b[?25l\x1b[44m世".as_bytes());
        let buffer = drawn(&parser, Rect::new(0, 0, 4, 1));
        assert_eq!(buffer[(0, 0)].symbol(), "世");
        assert_eq!(buffer[(1, 0)].bg, Color::Reset);
    }

    #[test]
    fn the_cursor_follows_the_offset_of_the_area() {
        let parser = parse(2, 4, b"a\r\nb");
        let buffer = drawn(&parser, Rect::new(3, 2, 4, 2));
        assert!(buffer[(4, 3)].modifier.contains(Modifier::REVERSED));
        assert!(!buffer[(4, 2)].modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn a_cursor_outside_the_area_is_not_drawn() {
        let beyond_the_width = parse(3, 10, b"abcd");
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 3));
        render(
            beyond_the_width.screen(),
            &mut buffer,
            Rect::new(0, 0, 4, 1),
        );
        assert!(!buffer[(4, 0)].modifier.contains(Modifier::REVERSED));

        let below_the_height = parse(3, 10, b"a\r\n");
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 3));
        render(
            below_the_height.screen(),
            &mut buffer,
            Rect::new(0, 0, 4, 1),
        );
        assert!(!buffer[(0, 1)].modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn a_wide_character_is_drawn_once() {
        let parser = parse(1, 4, "世a".as_bytes());
        let buffer = drawn(&parser, Rect::new(0, 0, 4, 1));
        assert_eq!(buffer[(0, 0)].symbol(), "世");
        assert_eq!(buffer[(2, 0)].symbol(), "a");
    }
}
