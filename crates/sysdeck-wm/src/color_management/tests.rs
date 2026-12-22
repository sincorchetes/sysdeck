#![allow(clippy::unwrap_used)]

use super::*;
use sysdeck_color::Primaries as Panel;

fn display(red: (f32, f32), green: (f32, f32)) -> Display {
    Display {
        primaries: Some(Panel {
            red,
            green,
            blue: (0.15, 0.06),
            white: (0.3127, 0.3290),
        }),
        ..Display::default()
    }
}

#[test]
fn a_monitor_that_says_nothing_is_srgb() {
    assert_eq!(description_of(None), ImageDescription::srgb());
    assert_eq!(
        description_of(Some(&Display::default())),
        ImageDescription::srgb()
    );
}

#[test]
fn a_panel_of_the_srgb_corners_is_called_srgb() {
    let described = description_of(Some(&display((0.64, 0.33), (0.30, 0.60))));
    assert_eq!(described.named_primaries, Some(Primaries::Srgb));
}

#[test]
fn a_wider_panel_keeps_its_own_corners_and_no_name() {
    let described = description_of(Some(&display((0.664, 0.325), (0.308, 0.628))));
    assert_eq!(described.named_primaries, None);
    assert_eq!(described.chromaticities[0], [664_000, 325_000]);
    assert_eq!(described.chromaticities[1], [308_000, 628_000]);
}

#[test]
fn what_cannot_be_a_coordinate_is_clamped() {
    assert_eq!(millionths(f32::NAN), 0);
    assert_eq!(millionths(f32::INFINITY), 0);
    assert_eq!(millionths(-3.0), 0);
    assert_eq!(millionths(7.0), 1_000_000);
}
