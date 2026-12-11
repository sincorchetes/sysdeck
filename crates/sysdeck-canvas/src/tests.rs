use super::*;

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
