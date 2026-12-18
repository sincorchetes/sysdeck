use super::*;

/// A row of `width` pixels whose blue is ten times its place.
fn ramp(width: u32) -> Vec<u8> {
    (0..width).flat_map(|x| [(x * 10) as u8, 0, 0, 0]).collect()
}

fn blues(pixels: &[u8]) -> Vec<u8> {
    pixels.chunks(4).map(|pixel| pixel[0]).collect()
}

#[test]
fn blocks_take_the_average_of_what_they_cover() {
    let mut pixels = ramp(25);
    let mut surface = Surface::new(&mut pixels, 25, 1).unwrap();
    pixelate(&mut surface, Point::new(0, 0), Point::new(24, 0));
    let kept = blues(&pixels);
    // 0, 10 ... 90 average 45; 100 ... 190 average 145; 200 ... 240 average 220.
    assert!(kept[..10].iter().all(|b| *b == 45));
    assert!(kept[10..20].iter().all(|b| *b == 145));
    assert!(kept[20..].iter().all(|b| *b == 220));
    assert!(pixels.chunks(4).all(|pixel| pixel[3] == 0xff));
}

#[test]
fn blocks_start_at_the_corner_of_the_area_and_leave_the_rest() {
    let mut pixels = ramp(25);
    let mut surface = Surface::new(&mut pixels, 25, 1).unwrap();
    // The corners the other way round.
    pixelate(&mut surface, Point::new(14, 0), Point::new(5, 0));
    let kept = blues(&pixels);
    assert_eq!(kept[..5], [0, 10, 20, 30, 40]);
    assert!(kept[5..15].iter().all(|b| *b == 95));
    assert_eq!(kept[15], 150);
}

#[test]
fn blocks_are_square_over_rows_too() {
    let mut pixels: Vec<u8> = (0..4u32).flat_map(|y| [(y * 60) as u8, 0, 0, 0]).collect();
    let mut surface = Surface::new(&mut pixels, 1, 4).unwrap();
    pixelate(&mut surface, Point::new(0, 0), Point::new(0, 3));
    assert_eq!(blues(&pixels), [90; 4]);
}

#[test]
fn an_area_outside_the_picture_is_cut_or_left() {
    let mut pixels = ramp(5);
    let before = pixels.clone();
    let mut surface = Surface::new(&mut pixels, 5, 1).unwrap();
    pixelate(&mut surface, Point::new(10, 0), Point::new(20, 0));
    blur(&mut surface, Point::new(-9, 0), Point::new(-1, 0));
    pixelate(&mut surface, Point::new(0, 5), Point::new(4, 9));
    blur(&mut surface, Point::new(0, -9), Point::new(4, -1));
    assert_eq!(pixels, before);
    let mut surface = Surface::new(&mut pixels, 5, 1).unwrap();
    pixelate(&mut surface, Point::new(-100, -100), Point::new(100, 100));
    assert_eq!(blues(&pixels), [20; 5]);
}

#[test]
fn blur_spreads_a_point_and_keeps_a_flat_color() {
    let mut pixels = vec![0u8; 21 * 4];
    pixels[10 * 4] = 255;
    let mut surface = Surface::new(&mut pixels, 21, 1).unwrap();
    blur(&mut surface, Point::new(0, 0), Point::new(20, 0));
    let kept = blues(&pixels);
    assert!(kept[10] < 255 && kept[10] > 0);
    assert!(kept[4] > 0 && kept[16] > 0);
    assert_eq!(kept[8], kept[12]);
    assert!(kept[10] > kept[6]);
    assert!(pixels.chunks(4).all(|pixel| pixel[3] == 0xff));
    let mut flat = vec![77u8; 8 * 8 * 4];
    let mut surface = Surface::new(&mut flat, 8, 8).unwrap();
    blur(&mut surface, Point::new(1, 1), Point::new(6, 6));
    assert!(
        flat.iter()
            .enumerate()
            .all(|(at, byte)| at % 4 == 3 || *byte == 77)
    );
}

#[test]
fn blur_goes_both_ways_and_stays_in_the_area() {
    let mut pixels = vec![0u8; 9 * 9 * 4];
    let middle = (4 * 9 + 4) * 4;
    pixels[middle] = 200;
    let mut surface = Surface::new(&mut pixels, 9, 9).unwrap();
    blur(&mut surface, Point::new(2, 2), Point::new(6, 6));
    let at = |x: usize, y: usize| pixels[(y * 9 + x) * 4];
    assert!(at(4, 4) > 0 && at(4, 4) < 200);
    assert!(at(4, 2) > 0, "up");
    assert!(at(2, 4) > 0, "left");
    assert_eq!(at(4, 2), at(2, 4));
    // Outside the area nothing moved, not even alpha.
    assert_eq!(at(1, 4), 0);
    assert_eq!(pixels[(4 * 9 + 1) * 4 + 3], 0);
    assert_eq!(pixels[(4 * 9 + 2) * 4 + 3], 0xff);
}

#[test]
fn smoothing_averages_the_reach_and_counts_the_edges_less() {
    let mut line = [[0u8; 3]; 3];
    line[1] = [90, 60, 30];
    smooth(&mut line);
    assert_eq!(line, [[30, 20, 10]; 3]);
    let mut long = [[0u8; 3]; 40];
    long[20] = [130, 0, 0];
    smooth(&mut long);
    // The box is 13 wide in the middle.
    assert_eq!(long[20][0], 10);
    assert_eq!(long[14][0], 10);
    assert_eq!(long[13][0], 0);
    assert_eq!(long[26][0], 10);
    assert_eq!(long[27][0], 0);
}
