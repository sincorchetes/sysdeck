use super::*;
use crate::text::runs;

#[test]
fn with_a_scale_everything_takes_that_many_pixels() {
    assert_eq!(
        [scale_of(-1), scale_of(0), scale_of(2), scale_of(9)],
        [1, 1, 2, 4]
    );
    // Two by two of the screen, four by four of the surface.
    let mut pixels = [0u8; 64];
    Canvas::scaled(&mut pixels, 2, 2).rectangle(1, 1, 1, 1, Color::rgb(7, 7, 7));
    let painted = |pixels: &[u8]| -> Vec<usize> {
        let all = pixels.as_chunks::<4>().0.iter().enumerate();
        all.filter(|(_, p)| p[0] != 0).map(|(at, _)| at).collect()
    };
    assert_eq!(painted(&pixels), [10, 11, 14, 15]);

    let mut rounded = [0u8; 64];
    Canvas::scaled(&mut rounded, 2, 2).rounded(0, 1, 2, 1, 0, Color::rgb(7, 7, 7));
    assert_eq!(painted(&rounded), (8..16).collect::<Vec<_>>());
}

#[test]
fn text_is_drawn_larger_at_a_scale() {
    let mut writer = Writer::new();
    let mut line = writer.line("MM", 10.0);
    let mut extent = |scale: u32| {
        let side = 40 * scale;
        let mut pixels = vec![0u8; (side * side * 4) as usize];
        let mut canvas = Canvas::scaled(&mut pixels, 40, scale);
        writer.draw(&mut canvas, &mut line, 5, 5, Color::rgb(255, 255, 255));
        let lit = pixels.as_chunks::<4>().0.iter().zip(0..);
        lit.filter(|(p, _)| p[0] != 0)
            .map(|(_, at): (_, u32)| (at % side, at / side))
            .fold((side, 0), |(left, right), (x, _)| {
                (left.min(x), right.max(x))
            })
    };
    let (one, two) = (extent(1), extent(2));
    assert!(two.0.abs_diff(one.0 * 2) <= 2, "{one:?} {two:?}");
    assert!(two.1.abs_diff(one.1 * 2) <= 3, "{one:?} {two:?}");
}

#[test]
fn a_color_of_the_profile_is_drawn_as_it_is() {
    let drawn = color(sysdeck_look::Rgb(1, 2, 3));
    assert_eq!(drawn, Color::rgba(1, 2, 3, 255));
}

#[test]
fn half_a_letter_is_half_the_way() {
    let mut pixels = [100u8; 4];
    Canvas::new(&mut pixels, 1).blend(0, 0, Color::rgba(200, 200, 200, 128));
    assert_eq!(pixels, [150, 150, 150, 100]);
}

#[test]
fn a_pixel_is_blended_inside_the_picture_only() {
    let mut pixels = [0u8; 16];
    let mut canvas = Canvas::new(&mut pixels, 2);
    canvas.blend(1, 1, Color::rgba(200, 100, 50, 255));
    canvas.blend(0, 0, Color::rgba(255, 255, 255, 0));
    for (x, y) in [(-1, 0), (2, 0), (0, 2), (0, -1)] {
        canvas.blend(x, y, Color::rgb(9, 9, 9));
    }
    let mut expected = [0u8; 16];
    expected[12..15].copy_from_slice(&[50, 100, 200]);
    assert_eq!(pixels, expected);
}

#[test]
fn filling_paints_every_pixel_blue_first() {
    let mut pixels = [0u8; 8];
    Canvas::new(&mut pixels, 2).fill(Color::rgb(1, 2, 3));
    assert_eq!(pixels, [3, 2, 1, 0xff, 3, 2, 1, 0xff]);
}

#[test]
fn a_rectangle_is_cut_at_the_edges() {
    // Three by three.
    let mut pixels = [0u8; 36];
    Canvas::new(&mut pixels, 3).rectangle(-1, 1, 3, 9, Color::rgb(7, 7, 7));
    let painted: Vec<usize> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, pixel)| pixel[0] == 7)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(painted, [3, 4, 6, 7]);
}

#[test]
fn a_rounded_rectangle_is_opaque_and_leaves_its_corners_out() {
    const SIDE: u32 = 20;
    let mut pixels = vec![0u8; (SIDE * SIDE * 4) as usize];
    Canvas::new(&mut pixels, SIDE).rounded(2, 3, 14, 10, 4, Color::rgb(1, 2, 3));
    let at = |x: u32, y: u32| {
        let start = ((y * SIDE + x) * 4) as usize;
        pixels[start..start + 4].to_vec()
    };
    // The middle, and the middle of each side.
    for (x, y) in [(9, 8), (2, 8), (15, 8), (9, 3), (9, 12)] {
        assert_eq!(at(x, y), [3, 2, 1, 0xff], "{x} {y}");
    }
    // The four corners and what is outside.
    for (x, y) in [
        (2, 3),
        (15, 3),
        (2, 12),
        (15, 12),
        (1, 8),
        (16, 8),
        (9, 2),
        (9, 13),
    ] {
        assert_eq!(at(x, y), [0, 0, 0, 0], "{x} {y}");
    }
}

#[test]
fn the_corners_are_alike_and_never_bigger_than_half() {
    let painted = |width: u32, height: u32, radius| {
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        Canvas::new(&mut pixels, width).rounded(0, 0, width, height, radius, Color::rgb(9, 9, 9));
        let rows = pixels.chunks((width * 4) as usize);
        rows.map(|row| row.iter().step_by(4).filter(|b| **b == 9).count())
            .collect::<Vec<_>>()
    };
    assert_eq!(painted(14, 10, 4), [10, 12, 14, 14, 14, 14, 14, 14, 12, 10]);
    assert_eq!(painted(14, 6, 100), painted(14, 6, 3));
    assert_eq!(painted(6, 14, 100), painted(6, 14, 3));
}

#[test]
fn a_panel_is_a_square_with_a_thin_line_round_it() {
    let (line, fill) = (Color::rgb(1, 1, 1), Color::rgb(2, 2, 2));
    let mut pixels = vec![0u8; 40 * 50 * 4];
    Canvas::new(&mut pixels, 40).panel(4, 40, 40, line, fill);
    let at = |x: usize, y: usize| pixels[(y * 40 + x) * 4];
    // Lines at 6 from the sides and the bottom, 9 from the top, two thick.
    for (x, y) in [
        (20, 13),
        (20, 14),
        (20, 36),
        (20, 37),
        (6, 24),
        (7, 24),
        (32, 24),
        (33, 24),
    ] {
        assert_eq!(at(x, y), 1, "{x} {y}");
    }
    for (x, y) in [
        (0, 4),
        (39, 43),
        (20, 12),
        (20, 15),
        (5, 24),
        (8, 24),
        (34, 24),
        (20, 38),
    ] {
        assert_eq!(at(x, y), 2, "{x} {y}");
    }
    assert_eq!((at(20, 3), at(20, 44)), (0, 0));
    assert_eq!((at(8, 15), at(9, 15)), (1, 2), "the inner corner");
    assert_eq!((SIDE, TOP), (8, 11));
}

#[test]
fn in_monospace_every_letter_is_as_wide() {
    let mut writer = Writer::monospace();
    let narrow = writer.line("iiii", 20.0).width();
    assert_eq!(narrow, writer.line("MMMM", 20.0).width());
    let mut proportional = Writer::new();
    assert!(proportional.line("iiii", 20.0).width() < proportional.line("MMMM", 20.0).width());
}

#[test]
fn a_long_title_is_cut_before_the_far_corner() {
    let (line, fill) = (Color::rgb(1, 1, 1), Color::rgb(2, 2, 2));
    let mut pixels = vec![0u8; 200 * 60 * 4];
    let mut canvas = Canvas::new(&mut pixels, 200);
    canvas.panel(0, 200, 60, line, fill);
    Writer::monospace().title(&mut canvas, 0, &"M".repeat(80), Color::rgb(9, 9, 9), fill);
    let ink = |x: usize| (1..19).any(|y| ![0, 1, 2].contains(&pixels[(y * 200 + x) * 4]));
    assert!((100..150).any(ink));
    assert!(!(176..200).any(ink));
}

#[test]
fn emoji_are_cut_apart_to_be_drawn_in_color() {
    assert_eq!(
        runs("ab 🎉🍕 ñ"),
        [("ab ", false), ("🎉🍕", true), (" ñ", false)]
    );
    assert_eq!(runs("👩\u{200d}💻"), [("👩\u{200d}💻", true)]);
    assert_eq!(runs("♪ song"), [("♪ song", false)]);
    assert!(runs("").is_empty());
}

#[test]
fn the_title_opens_the_line_it_sits_on() {
    let (line, fill) = (Color::rgb(1, 1, 1), Color::rgb(2, 2, 2));
    let mut writer = Writer::monospace();
    let mut pixels = vec![0u8; 200 * 60 * 4];
    let mut canvas = Canvas::new(&mut pixels, 200);
    canvas.panel(0, 200, 60, line, fill);
    writer.title(&mut canvas, 0, "name", Color::rgb(9, 9, 9), fill);
    let at = |x: usize, y: usize| pixels[(y * 200 + x) * 4];
    // Open from 4 before the name; closed before that and after it.
    assert_eq!((at(13, 9), at(15, 9), at(180, 9)), (1, 2, 1));
    // Four letters of 13 points are about 31 wide: open to 4 past them.
    assert_eq!((at(51, 9), at(60, 9)), (2, 1));
    let inked = (1..19).any(|y| (18..50).any(|x| at(x, y) != 1 && at(x, y) != 2));
    assert!(inked);
}

#[test]
fn a_corner_cuts_less_the_further_from_the_edge() {
    let cuts: Vec<u32> = (0..6).map(|row| inset(5, row)).collect();
    assert_eq!(cuts, [3, 1, 1, 0, 0, 0]);
    assert_eq!(inset(0, 0), 0);
}

#[test]
fn a_paragraph_wraps_and_stops_at_its_lines() {
    let mut writer = Writer::new();
    let words = "one two three four five six seven eight nine ten ".repeat(4);
    let one = writer.paragraph("one", 10.0, 100.0, 3, false);
    assert_eq!(one.height(), 14);
    let many = writer.paragraph(&words, 10.0, 100.0, 3, false);
    assert_eq!(many.height(), 42);
    assert!(many.width() <= 100.0);
    let bold = writer.paragraph("MMMMMM", 20.0, 500.0, 1, true);
    let plain = writer.paragraph("MMMMMM", 20.0, 500.0, 1, false);
    assert!(bold.width() >= plain.width());
}

#[test]
fn a_line_is_wider_with_more_letters_and_is_drawn_where_asked() {
    let mut writer = Writer::new();
    let mut short = writer.line("MM", 20.0);
    assert!(writer.line("MMMM", 20.0).width() > short.width());

    let mut pixels = vec![0u8; 100 * 100 * 4];
    let mut canvas = Canvas::new(&mut pixels, 100);
    writer.draw(&mut canvas, &mut short, 40, 50, Color::rgb(255, 255, 255));
    let first = pixels.iter().position(|byte| *byte != 0).unwrap() / 4;
    assert!(first % 100 >= 40 && first / 100 >= 50, "{first}");
}

#[test]
fn a_letter_sits_in_the_middle_of_a_line_1_4_times_its_size() {
    let mut writer = Writer::new();
    let mut line = writer.line("M", 40.0);
    let mut pixels = vec![0u8; 100 * 100 * 4];
    let mut canvas = Canvas::new(&mut pixels, 100);
    assert_eq!(canvas.width(), 100);
    writer.draw(&mut canvas, &mut line, 0, 0, Color::rgb(255, 255, 255));
    let rows: Vec<usize> = pixels
        .chunks(400)
        .enumerate()
        .filter(|(_, row)| row.iter().any(|byte| *byte != 0))
        .map(|(at, _)| at)
        .collect();
    let middle = (rows.first().unwrap() + rows.last().unwrap()) / 2;
    // Half of 56, give or take what a font does above and below.
    assert!((24..=33).contains(&middle), "{middle}");
}
