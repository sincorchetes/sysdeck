use super::*;

/// The part of the desktop a screen takes: its corner and its size, as it is shown.
fn area() -> Rectangle<i32, Logical> {
    Rectangle::new((100, 50).into(), (200, 100).into())
}

fn at(point: (f64, f64), transform: Transform) -> (f64, f64) {
    let found = on_screen(point, transform, area());
    (found.x, found.y)
}

#[test]
fn a_screen_not_turned_takes_the_touch_where_it_is_on_the_panel() {
    assert_eq!(at((0.0, 0.0), Transform::Normal), (100.0, 50.0));
    assert_eq!(at((0.5, 0.25), Transform::Normal), (200.0, 75.0));
    assert_eq!(at((1.0, 1.0), Transform::Normal), (300.0, 150.0));
}

#[test]
fn a_screen_turned_a_quarter_one_way_finds_its_contents_where_they_were_turned_to() {
    // The contents turned a quarter against the clock: what was at the top left is at the bottom
    // left of the panel, and what was at the top right is at its top left.
    assert_eq!(at((0.0, 1.0), Transform::_90), (100.0, 50.0));
    assert_eq!(at((0.0, 0.0), Transform::_90), (300.0, 50.0));
    assert_eq!(at((1.0, 1.0), Transform::_90), (100.0, 150.0));
    // And the other way: the top left of the contents is at the top right of the panel.
    assert_eq!(at((1.0, 0.0), Transform::_270), (100.0, 50.0));
    assert_eq!(at((0.0, 0.0), Transform::_270), (100.0, 150.0));
    assert_eq!(at((1.0, 1.0), Transform::_270), (300.0, 50.0));
}

#[test]
fn a_screen_turned_half_a_turn_takes_the_touch_from_the_opposite_corner() {
    assert_eq!(at((0.0, 0.0), Transform::_180), (300.0, 150.0));
    assert_eq!(at((1.0, 1.0), Transform::_180), (100.0, 50.0));
}

#[test]
fn a_touch_of_a_panel_that_says_more_than_its_size_stays_on_the_screen() {
    for transform in [
        Transform::Normal,
        Transform::_90,
        Transform::_180,
        Transform::_270,
    ] {
        for point in [
            (-0.5, 0.5),
            (1.5, 0.5),
            (0.5, -2.0),
            (0.5, 9.0),
            (f64::MAX, f64::MIN),
        ] {
            let (x, y) = at(point, transform);
            assert!((100.0..=300.0).contains(&x), "{transform:?} {point:?} {x}");
            assert!((50.0..=150.0).contains(&y), "{transform:?} {point:?} {y}");
        }
    }
}

#[test]
fn the_seat_offers_touch_from_the_first_touch_screen_to_the_last() {
    assert_eq!(counted(0, true), (1, Offer::Start));
    assert_eq!(counted(1, true), (2, Offer::Keep));
    assert_eq!(counted(2, false), (1, Offer::Keep));
    assert_eq!(counted(1, false), (0, Offer::Stop));
    // One that goes when none was counted changes nothing, and the count does not wrap.
    assert_eq!(counted(0, false), (0, Offer::Keep));
    assert_eq!(counted(usize::MAX, true), (usize::MAX, Offer::Keep));
}
