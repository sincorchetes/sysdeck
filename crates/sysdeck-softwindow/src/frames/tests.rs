use std::num::NonZeroU16;

use sysdeck_canvas::{Canvas, Writer};
use sysdeck_softgrid::{CellSize, SoftGrid};

use super::*;

const SIZE: (u32, u32) = (4, 6);
/// The bytes of a row of the surface above.
const ROW: usize = 16;

fn frames() -> Frames {
    let mut frames = Frames::new(2);
    frames.resize(SIZE).unwrap();
    frames.wrote(0);
    frames.wrote(1);
    frames
}

/// One range, for what is due.
fn only(range: Range<usize>) -> Vec<Range<usize>> {
    vec![range]
}

fn rows(first: u32, count: u32) -> Rect {
    Rect {
        left: 0,
        top: first,
        width: SIZE.0,
        height: count,
    }
}

#[test]
fn a_surface_that_is_not_one_is_refused() {
    let mut frames = Frames::new(2);
    assert_eq!(frames.resize((0, 5)), Err(Refused::Empty));
    assert_eq!(frames.resize((5, 0)), Err(Refused::Empty));
    assert_eq!(frames.resize((u32::MAX, u32::MAX)), Err(Refused::TooBig));
    // 8192 by 8192 is 256 MiB: the most; one pixel more in a side is not.
    assert_eq!(frames.resize((8192, 8193)), Err(Refused::TooBig));
    assert_eq!(frames.resize((8192, 8192)), Ok(()));
    assert_eq!(frames.shadow().len(), MOST_BUFFER);
}

#[test]
fn a_new_size_makes_a_clear_copy_and_every_buffer_lacks_all_of_it() {
    let mut frames = Frames::new(2);
    frames.resize(SIZE).unwrap();
    assert_eq!(frames.shadow(), vec![0; ROW * 6]);
    assert_eq!(frames.due(0), only(0..ROW * 6));
    assert_eq!(frames.due(1), only(0..ROW * 6));
    assert_eq!(frames.pixels().1, SIZE.0);
}

#[test]
fn the_copy_is_painted_all_over_with_a_color() {
    let mut frames = frames();
    frames.fill([1, 2, 3, 255]);
    let all: Vec<u8> = [1, 2, 3, 255].repeat(SIZE.0 as usize * SIZE.1 as usize);
    assert_eq!(frames.shadow(), all);
    // What buffers lack is not changed by it: it is for a surface that is new.
    assert_eq!(frames.due(0), []);
}

#[test]
fn the_same_size_changes_nothing() {
    let mut frames = frames();
    frames.pixels().0[0] = 9;
    frames.resize(SIZE).unwrap();
    assert_eq!(frames.shadow()[0], 9);
    assert_eq!(frames.due(0), []);
    frames.resize((SIZE.0, SIZE.1 + 1)).unwrap();
    assert_eq!(frames.shadow()[0], 0);
    assert_eq!(frames.due(1).len(), 1);
}

#[test]
fn a_frame_is_lacked_by_every_buffer_until_it_is_written_into_it() {
    let mut frames = frames();
    frames.changed(&[rows(2, 2)]);
    assert_eq!(frames.due(0), only(2 * ROW..4 * ROW));
    assert_eq!(frames.due(1), only(2 * ROW..4 * ROW));
    frames.wrote(0);
    assert_eq!(frames.due(0), []);
    assert_eq!(frames.due(1), only(2 * ROW..4 * ROW));
}

#[test]
fn what_is_due_is_not_taken_until_it_was_written() {
    let mut frames = frames();
    frames.changed(&[rows(0, 1)]);
    assert_eq!(frames.due(0), frames.due(0));
    assert_eq!(frames.due(0), only(0..ROW));
}

#[test]
fn a_buffer_that_was_away_gets_what_it_missed_and_what_came_after() {
    let mut frames = frames();
    // Frame one: row 1, written into buffer 0.
    frames.changed(&[rows(1, 1)]);
    assert_eq!(frames.due(0), only(ROW..2 * ROW));
    frames.wrote(0);
    // Frame two: row 3, into buffer 1, which lacks row 1 as well.
    frames.changed(&[rows(3, 1)]);
    assert_eq!(frames.due(1), [ROW..2 * ROW, 3 * ROW..4 * ROW]);
    frames.wrote(1);
    // Frame three: buffer 0 lacks row 3 only.
    frames.changed(&[rows(5, 1)]);
    assert_eq!(frames.due(0), [3 * ROW..4 * ROW, 5 * ROW..6 * ROW]);
}

#[test]
fn rows_one_under_another_are_one_range_and_the_rest_are_apart() {
    let mut frames = frames();
    frames.changed(&[rows(0, 1), rows(1, 2), rows(4, 1)]);
    assert_eq!(frames.due(0), [0..3 * ROW, 4 * ROW..5 * ROW]);
}

#[test]
fn what_is_past_the_bottom_is_left_out_and_nothing_overflows() {
    let mut frames = frames();
    frames.changed(&[
        rows(6, 3),
        rows(100, 1),
        rows(5, 0),
        rows(u32::MAX, u32::MAX),
    ]);
    assert_eq!(frames.due(0), []);
    frames.changed(&[rows(4, u32::MAX)]);
    assert_eq!(frames.due(0), only(4 * ROW..6 * ROW));
}

#[test]
fn a_buffer_that_is_not_there_has_nothing_due() {
    let mut frames = frames();
    frames.changed(&[rows(0, 6)]);
    assert_eq!(frames.due(2), []);
    frames.wrote(2);
    assert_eq!(frames.due(0), only(0..6 * ROW));
}

// What the whole is for: painted through SoftGrid into the shadow copy and written by what is
// due into two buffers that take turns, each buffer is the picture after it was written.

fn parser(bytes: &[u8]) -> vt100::Parser {
    let rows = NonZeroU16::new(4).unwrap();
    let cols = NonZeroU16::new(10).unwrap();
    let mut parser = vt100::Parser::new(rows, cols, 0);
    parser.process(bytes);
    parser
}

#[test]
fn two_buffers_that_take_turns_are_the_picture_each_time_they_are_written() {
    let cell = CellSize {
        width: 8,
        height: 16,
    };
    let surface = (80, 64);
    let mut soft = SoftGrid::with_cell(Writer::monospace(), 12.0, cell);
    let mut frames = Frames::new(2);
    frames.resize(surface).unwrap();
    let mut buffers = [
        vec![0u8; frames.shadow().len()],
        vec![0u8; frames.shadow().len()],
    ];
    let mut screen = parser(b"one\r\ntwo\r\nthree\r\nfour");
    let steps: [&[u8]; 6] = [
        b"",
        b"\x1b[2;1Hx",
        b"\x1b[4;1H\x1b[41mred\x1b[0m",
        b"\x1b[2;1Hy",
        b"\x1b[1;1H\x1b[4munder",
        b"\x1b[3;1H            ",
    ];
    for (turn, step) in steps.into_iter().enumerate() {
        screen.process(step);
        let cursor = (turn % 2 == 0).then_some((turn as u16 % 4, 3));
        let (pixels, width) = frames.pixels();
        let mut canvas = Canvas::new(pixels, width);
        let damage = soft.draw(&mut canvas, surface, screen.screen(), cursor);
        frames.changed(&damage);
        let mine = turn % 2;
        for range in frames.due(mine) {
            buffers[mine][range.clone()].copy_from_slice(&frames.shadow()[range]);
        }
        frames.wrote(mine);
        assert_eq!(buffers[mine], frames.shadow(), "turn {turn}");
    }
}
