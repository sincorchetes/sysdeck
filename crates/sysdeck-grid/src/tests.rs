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
    assert_eq!(&*found[0].text, "a");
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
    assert_eq!((&*found[2].text, found[2].width), ("世", 2));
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
fn a_kept_grid_gives_what_a_fresh_one_does_after_each_change() {
    let mut parser = screen(b"one\r\ntwo");
    let mut kept = Grid::default();
    for change in [
        &b""[..],
        b"\x1b[1;1Hx",
        b"\x1b[2;1H\x1b[31mred",
        b"\x1b[2J",
        b"\x1b[?1049h",
    ] {
        parser.process(change);
        let fresh = cells(parser.screen());
        assert_eq!(flatten(kept.update(parser.screen())), fresh, "{change:?}");
    }
}

#[test]
fn a_kept_grid_follows_the_screen_when_it_changes_size() {
    let mut parser = screen(b"abc\r\ndef");
    let mut kept = Grid::default();
    kept.update(parser.screen());
    parser
        .screen_mut()
        .set_size(NonZeroU16::new(2).unwrap(), NonZeroU16::new(2).unwrap());
    assert_eq!(
        flatten(kept.update(parser.screen())),
        cells(parser.screen())
    );
}

#[test]
fn a_hidden_cursor_is_not_drawn() {
    assert_eq!(cursor(screen(b"ab").screen()), Some((0, 2)));
    assert_eq!(cursor(screen(b"ab\x1b[?25l").screen()), None);
}

#[test]
fn the_cube_of_the_256_colors_steps_by_each_of_its_three_digits() {
    assert_eq!(indexed(22), [0, 95, 0]);
    assert_eq!(indexed(17), [0, 0, 95]);
    assert_eq!(indexed(52), [95, 0, 0]);
}

#[test]
fn a_dim_cell_is_halfway_between_its_two_colors() {
    let parser = screen(b"\x1b[2mx");
    let found = cells(parser.screen());
    assert_eq!(found[0].foreground, [117, 122, 145]);
}

fn print_of(bytes: &[u8]) -> u64 {
    fingerprint(screen(bytes).screen(), 0, 1)
}

#[test]
fn the_fingerprint_tells_apart_every_color_of_a_cell() {
    let prints = [
        print_of(b"x"),
        print_of(b"\x1b[31mx"),
        print_of(b"\x1b[32mx"),
        print_of(b"\x1b[38;2;1;2;3mx"),
        print_of(b"\x1b[38;2;3;2;1mx"),
        print_of(b"\x1b[38;2;1;2;4mx"),
        print_of(b"\x1b[38;2;0;0;1mx"),
        print_of(b"\x1b[41mx"),
        print_of(b"\x1b[42mx"),
        print_of(b"\x1b[48;2;1;2;3mx"),
        print_of(b"\x1b[48;2;3;2;1mx"),
    ];
    let mut sorted = prints.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), prints.len());
}

#[test]
fn the_fingerprint_tells_apart_the_look_of_a_cell() {
    let plain = print_of(b"x");
    for look in [
        &b"\x1b[1m"[..],
        b"\x1b[3m",
        b"\x1b[4m",
        b"\x1b[7m",
        b"\x1b[2m",
    ] {
        let mut bytes = look.to_vec();
        bytes.push(b'x');
        assert_ne!(print_of(&bytes), plain, "{look:?}");
    }
}

#[test]
fn a_row_that_did_not_change_is_not_read_again() {
    let parser = screen(b"one\r\ntwo");
    let mut kept = Grid::default();
    let first = kept.update(parser.screen())[0].cells[0].text.clone();
    let second = kept.update(parser.screen())[0].cells[0].text.clone();
    assert!(Arc::ptr_eq(&first, &second));
}
