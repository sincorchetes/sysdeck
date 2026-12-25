use super::*;

fn rect(x: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y: 0,
        width,
        height,
    }
}

#[test]
fn the_pointer_stays_on_a_screen() {
    // A laptop with a taller TV to its right.
    let screens = [rect(0, 100, 50), rect(100, 200, 120)];
    let at = |x: f64, y: f64| nearest(&screens, (x, y).into()).map(|p| (p.x, p.y));

    assert_eq!(at(10.0, 10.0), Some((10.0, 10.0)));
    assert_eq!(at(150.0, 100.0), Some((150.0, 100.0)));
    assert_eq!(at(-5.0, 80.0), Some((0.0, 49.0)));
    assert_eq!(at(500.0, 500.0), Some((299.0, 119.0)));
    // Below the laptop and nearer to it than to the TV.
    assert_eq!(at(50.0, 60.0), Some((50.0, 49.0)));
    // Leaving the bottom of the TV towards the left, below the laptop.
    assert_eq!(at(99.0, 110.0), Some((100.0, 110.0)));
    assert_eq!(nearest(&[], (1.0, 1.0).into()), None);
}

#[test]
fn a_screen_turned_a_quarter_shows_its_mode_on_its_side() {
    use sysdeck_compositor::output::{Mode, PhysicalProperties, Subpixel};
    use sysdeck_compositor::utils::Transform;

    let output = Output::new(
        "DP-1".into(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: String::new(),
            model: String::new(),
            serial_number: String::new(),
        },
    );
    assert_eq!(pixels_of(&output), None);
    let mode = Mode {
        size: (1920, 1080).into(),
        refresh: 60_000,
    };
    output.change_current_state(Some(mode), Some(Transform::Normal), None, None);
    assert_eq!(pixels_of(&output), Some((1920, 1080)));
    for (turn, size) in [
        (Transform::_90, (1080, 1920)),
        (Transform::_180, (1920, 1080)),
        (Transform::_270, (1080, 1920)),
    ] {
        output.change_current_state(None, Some(turn), None, None);
        assert_eq!(pixels_of(&output), Some(size), "{turn:?}");
    }
}
