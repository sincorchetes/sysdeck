#![allow(clippy::unwrap_used)]

use sysdeck_compositor::wayland::color_management::ImageDescription;
use sysdeck_look::Rgb;

use super::{backdrop, solid};
use crate::color_policy::{Draw, Mode, draw};

fn on_hdr() -> Draw {
    draw(Mode::On, None, &ImageDescription::hdr10())
}

#[test]
fn a_color_as_it_is_is_the_bytes_of_the_profile_over_255() {
    let [red, green, blue, alpha] = solid(Draw::AsIs, Rgb(255, 0, 51));
    assert_eq!([red, green, alpha], [1.0, 0.0, 1.0]);
    assert!((blue - 0.2).abs() < 1e-6);
}

#[test]
fn on_an_hdr_screen_black_stays_black_and_is_opaque() {
    assert_eq!(solid(on_hdr(), Rgb(0, 0, 0)), [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn on_an_hdr_screen_the_white_of_the_profile_is_the_white_of_sdr_at_203_nits() {
    let [red, green, blue, alpha] = solid(on_hdr(), Rgb(255, 255, 255));
    assert_eq!(alpha, 1.0);
    for channel in [red, green, blue] {
        assert!((channel - 0.5806).abs() < 0.001, "{channel}");
    }
}

#[test]
fn behind_everything_is_black_while_locked_and_the_base_color_otherwise() {
    let base = Rgb(30, 30, 46);
    assert_eq!(backdrop(true, base, on_hdr()), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(backdrop(false, base, Draw::AsIs), solid(Draw::AsIs, base));
    assert_eq!(backdrop(false, base, on_hdr()), solid(on_hdr(), base));
    assert_ne!(
        backdrop(false, base, Draw::AsIs),
        backdrop(true, base, Draw::AsIs)
    );
}

#[test]
fn on_an_hdr_screen_a_color_is_not_left_as_it_is() {
    let color = Rgb(40, 90, 200);
    assert_ne!(solid(on_hdr(), color), solid(Draw::AsIs, color));
}
