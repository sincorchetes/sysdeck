//! A panel and its title that start away from the edge, as a box in the middle of a screen.

use super::*;

#[test]
fn a_panel_can_start_away_from_the_edge_and_is_the_same_panel() {
    let (line, fill) = (Color::rgb(1, 1, 1), Color::rgb(2, 2, 2));
    let mut moved = vec![0u8; 60 * 50 * 4];
    Canvas::new(&mut moved, 60).panel_at(10, 4, 40, 40, line, fill);
    let mut home = vec![0u8; 40 * 50 * 4];
    Canvas::new(&mut home, 40).panel(4, 40, 40, line, fill);
    // Each row of the moved one holds the row of the other, ten pixels in.
    for y in 0..50 {
        let row = |pixels: &[u8], width: usize, from: usize| {
            (0..40)
                .map(|x| pixels[(y * width + from + x) * 4])
                .collect::<Vec<_>>()
        };
        assert_eq!(row(&moved, 60, 10), row(&home, 40, 0), "row {y}");
    }
    // Nothing outside its sides.
    let at = |x: usize, y: usize| moved[(y * 60 + x) * 4];
    assert_eq!((at(9, 20), at(50, 20), at(0, 20), at(59, 20)), (0, 0, 0, 0));
    // The line is ten pixels further in than at the edge.
    assert_eq!((at(16, 24), at(17, 24), at(15, 24)), (1, 1, 2));
}

#[test]
fn text_sits_as_far_down_at_a_scale_as_the_scale_says() {
    let mut writer = Writer::new();
    let mut line = writer.line("MM", 20.0);
    let mut first_row = |scale: u32| {
        let (wide, side) = (60, 60 * scale);
        let mut pixels = vec![0u8; (side * side * 4) as usize];
        let mut canvas = Canvas::scaled(&mut pixels, wide, scale);
        writer.draw(&mut canvas, &mut line, 5, 5, Color::rgb(255, 255, 255));
        let lit = pixels.as_chunks::<4>().0.iter().zip(0..);
        lit.filter(|(pixel, _)| pixel[0] != 0)
            .map(|(_, at): (_, u32)| at / side)
            .min()
            .unwrap()
    };
    let (one, three) = (first_row(1), first_row(3));
    assert!(three.abs_diff(one * 3) <= 3, "{one} {three}");
}

#[test]
fn a_title_sits_on_the_line_of_a_panel_that_starts_away_from_the_edge() {
    let (line, fill) = (Color::rgb(1, 1, 1), Color::rgb(2, 2, 2));
    let mut writer = Writer::monospace();
    let mut pixels = vec![0u8; 300 * 60 * 4];
    let mut canvas = Canvas::new(&mut pixels, 300);
    canvas.panel_at(50, 0, 200, 60, line, fill);
    writer.title_in(&mut canvas, (50, 0, 150), "name", Color::rgb(9, 9, 9), fill);
    let at = |x: usize, y: usize| pixels[(y * 300 + x) * 4];
    // Open from 4 before the name, which is 50 further along than with no distance.
    assert_eq!((at(63, 9), at(65, 9), at(230, 9)), (1, 2, 1));
    assert_eq!((at(101, 9), at(110, 9)), (2, 1));
    let inked = (1..19).any(|y| (68..100).any(|x| at(x, y) != 1 && at(x, y) != 2));
    assert!(inked);
    // And nothing was drawn where the name would be with no distance.
    assert!((1..19).all(|y| (18..50).all(|x| at(x, y) == 0)));
}
