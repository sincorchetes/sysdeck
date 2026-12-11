use super::*;

fn area(x: u32, y: u32, width: u32, height: u32) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn dragging_any_way_chooses_the_area_between_the_points() {
    let mut selection = Selection::default();
    assert!(!selection.drag((5, 5)), "nothing is held");
    assert_eq!(selection.area(), None);

    selection.press((10, 20));
    assert!(selection.drag((4, 29)));
    assert!(!selection.drag((4, 29)));
    assert_eq!(selection.area(), Some(area(4, 20, 7, 10)));
    assert_eq!(selection.release(), Some(area(4, 20, 7, 10)));
    assert_eq!(selection.area(), None);
}

#[test]
fn a_click_chooses_nothing() {
    for to in [(10, 10), (12, 40), (40, 12)] {
        let mut selection = Selection::default();
        selection.press((10, 10));
        selection.drag(to);
        assert_eq!(selection.release(), None, "{to:?}");
    }
    let mut selection = Selection::default();
    selection.press((10, 10));
    selection.drag((13, 13));
    assert_eq!(selection.release(), Some(area(10, 10, 4, 4)));
}

fn white(width: u32, height: u32) -> Image {
    Image {
        width,
        height,
        pixels: vec![200; (width * height * 4) as usize],
    }
}

#[test]
fn a_point_is_kept_inside_the_picture() {
    let image = white(10, 5);
    assert_eq!(pixel((3.9, 2.0), &image), (3, 2));
    assert_eq!(pixel((-4.0, 99.0), &image), (0, 4));
    assert_eq!(pixel((10.0, -1.0), &image), (9, 0));
}

#[test]
fn all_is_dim_until_chosen_and_the_line_is_outside_it() {
    let image = white(12, 12);
    let mut canvas = vec![0; 12 * 12 * 4];
    paint(&mut canvas, &image, None, [1, 2, 3]);
    assert!(canvas.chunks(4).all(|p| p == [100, 100, 100, 255]));

    paint(&mut canvas, &image, Some(area(4, 4, 3, 3)), [1, 2, 3]);
    let at = |x: usize, y: usize| canvas[(y * 12 + x) * 4..(y * 12 + x) * 4 + 4].to_vec();
    for (x, y) in [(4, 4), (6, 6), (5, 5)] {
        assert_eq!(at(x, y), [200, 200, 200, 255], "{x} {y}");
    }
    for (x, y) in [
        (2, 5),
        (3, 5),
        (7, 5),
        (8, 5),
        (5, 2),
        (5, 7),
        (5, 8),
        (2, 2),
        (7, 7),
        (8, 8),
    ] {
        assert_eq!(at(x, y), [3, 2, 1, 255], "{x} {y}");
    }
    for (x, y) in [(1, 5), (9, 5), (5, 1), (5, 9), (0, 0)] {
        assert_eq!(at(x, y), [100, 100, 100, 255], "{x} {y}");
    }

    // Further from the corner of the picture, the line is still two wide.
    paint(&mut canvas, &image, Some(area(8, 8, 2, 2)), [1, 2, 3]);
    let blue = |x: usize, y: usize| canvas[(y * 12 + x) * 4];
    assert_eq!((blue(6, 9), blue(9, 6)), (3, 3));
    assert_eq!((blue(5, 9), blue(9, 5)), (100, 100));
}
