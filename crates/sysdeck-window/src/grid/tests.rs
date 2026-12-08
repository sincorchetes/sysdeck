use std::num::NonZeroU16;

use super::*;

fn screen(bytes: &[u8]) -> vt100::Parser {
    let rows = NonZeroU16::new(4).unwrap();
    let cols = NonZeroU16::new(20).unwrap();
    let mut parser = vt100::Parser::new(rows, cols, 0);
    parser.process(bytes);
    parser
}

#[test]
fn only_cells_that_show_something_are_taken() {
    let parser = screen(b"a \x1b[41m \x1b[0m \x1b[4m \x1b[0m");
    let found = cells(parser.screen());
    let columns: Vec<_> = found.iter().map(|c| c.col).collect();
    assert_eq!(columns, [0, 2, 4]);
    assert_eq!(found[0].text, "a");
    assert_eq!(found[1].background, indexed(1));
    assert!(found[2].underline);
}

#[test]
fn colors_attributes_and_wide_characters_are_kept() {
    let parser = screen("\x1b[1;3;38;2;1;2;3mx\x1b[0;7my\x1b[0m世".as_bytes());
    let found = cells(parser.screen());
    assert!(found[0].bold && found[0].italic);
    assert_eq!(found[0].foreground, [1, 2, 3]);
    assert_eq!(
        (found[1].foreground, found[1].background),
        (BACKGROUND, FOREGROUND)
    );
    assert_eq!((found[2].text.as_str(), found[2].width), ("世", 2));
    assert_eq!(found.len(), 3, "its second half is not another cell");
}

#[test]
fn the_256_colors_are_those_of_xterm() {
    assert_eq!(indexed(16), [0, 0, 0]);
    assert_eq!(indexed(196), [255, 0, 0]);
    assert_eq!(indexed(231), [255, 255, 255]);
    assert_eq!(indexed(232), [8, 8, 8]);
    assert_eq!(indexed(255), [238, 238, 238]);
}

#[test]
fn a_hidden_cursor_is_not_drawn() {
    assert_eq!(cursor(screen(b"ab").screen()), Some((0, 2)));
    assert_eq!(cursor(screen(b"ab\x1b[?25l").screen()), None);
}
