use super::*;

#[test]
fn only_what_changed_is_told() {
    let nothing = Changed::default().frame();
    assert_eq!(
        (nothing.pressure, nothing.distance, nothing.tilt),
        (None, None, None)
    );
    assert_eq!(
        (nothing.rotation, nothing.slider, nothing.wheel),
        (None, None, None)
    );

    let pressed = Changed {
        pressure: Some(0.5),
        tilt: Some((10.0, -20.0)),
        ..Changed::default()
    }
    .frame();
    assert_eq!(pressed.pressure, Some(0.5));
    assert_eq!(pressed.tilt, Some((10.0, -20.0)));
    assert_eq!(
        (pressed.distance, pressed.rotation, pressed.slider),
        (None, None, None)
    );
    assert_eq!(pressed.wheel, None);
}

#[test]
fn each_axis_goes_to_its_own_place_in_the_frame() {
    let frame = Changed {
        pressure: Some(0.1),
        distance: Some(0.2),
        tilt: Some((0.3, 0.4)),
        rotation: Some(0.5),
        slider: Some(0.6),
        wheel: Some((15.0, 1)),
    }
    .frame();
    assert_eq!(frame.pressure, Some(0.1));
    assert_eq!(frame.distance, Some(0.2));
    assert_eq!(frame.tilt, Some((0.3, 0.4)));
    assert_eq!(frame.rotation, Some(0.5));
    assert_eq!(frame.slider, Some(0.6));
    assert_eq!(frame.wheel, Some((15.0, 1)));
}
